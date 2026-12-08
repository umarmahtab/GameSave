use crate::backup::{self, describe, Game, Result, Snapshot};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager, State};
use uuid::Uuid;
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    },
};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    root: Option<PathBuf>,
    drive_key: Option<Uuid>,
    games: Vec<Game>,
}
pub struct Store {
    path: PathBuf,
    settings: Settings,
    runtime: HashMap<Uuid, Watch>,
}
#[derive(Default)]
struct Watch {
    running: bool,
    due: Option<Instant>,
    issue: Option<String>,
}
#[derive(Serialize)]
pub struct View {
    settings: Settings,
    running: Vec<Uuid>,
    issues: HashMap<Uuid, String>,
    ready: bool,
}
#[derive(Serialize)]
pub struct Entry {
    id: Uuid,
    time: chrono::DateTime<chrono::Utc>,
    kind: String,
    label: String,
    count: usize,
}
impl From<Snapshot> for Entry {
    fn from(value: Snapshot) -> Self {
        Self {
            id: value.id,
            time: value.time,
            kind: value.kind,
            label: value.label,
            count: value.files.len(),
        }
    }
}
type Shared<'a> = State<'a, Mutex<Store>>;

fn processes() -> Result<HashSet<String>> {
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return Err(describe(std::io::Error::last_os_error()));
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(handle, &mut entry) == 0 {
            let error = std::io::Error::last_os_error();
            CloseHandle(handle);
            return Err(describe(error));
        }
        let mut names = HashSet::new();
        loop {
            let length = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            names.insert(String::from_utf16_lossy(&entry.szExeFile[..length]).to_lowercase());
            if Process32NextW(handle, &mut entry) == 0 {
                break;
            }
        }
        CloseHandle(handle);
        Ok(names)
    }
}

fn is_running(game: &Game, names: &HashSet<String>) -> bool {
    names.contains(
        &game
            .exe
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase(),
    )
}

fn root(settings: &Settings) -> Result<&Path> {
    let root = settings
        .root
        .as_deref()
        .ok_or("Choose a backup folder first.")?;
    backup::plain_folder(root).map_err(|error| {
        format!("{error}. Reconnect the backup drive or choose its current location in Settings.")
    })?;
    let actual = backup::read_json::<Uuid>(&root.join(".gamesave-library.json")).ok();
    if actual != settings.drive_key || actual.is_none() {
        return Err(format!(
            "GameSave could not verify the backup folder at {}. Reconnect the original drive or select the folder again in Settings.",
            root.display()
        ));
    }
    Ok(root)
}

impl Store {
    pub fn load(path: PathBuf) -> Result<Self> {
        let settings: Settings = if path.exists() {
            backup::read_json(&path)?
        } else {
            Settings::default()
        };
        let runtime = settings
            .games
            .iter()
            .map(|game| {
                (
                    game.id,
                    Watch {
                        due: Some(Instant::now() + Duration::from_secs(6)),
                        ..Watch::default()
                    },
                )
            })
            .collect();
        Ok(Self {
            path,
            settings,
            runtime,
        })
    }
    fn save(&mut self, settings: Settings) -> Result<()> {
        backup::atomic_json(&self.path, &settings)?;
        self.settings = settings;
        Ok(())
    }
    fn game(&self, id: Uuid) -> Result<&Game> {
        self.settings
            .games
            .iter()
            .find(|game| game.id == id)
            .ok_or_else(|| "Choose a game.".into())
    }
    fn checked_backup_folder(&self, folder: &Path) -> Result<&Path> {
        let selected = root(&self.settings)?;
        let resolved = clean(selected)
            .map_err(|error| format!("Could not verify the backup folder: {error}"))?;
        if selected != folder || resolved != selected {
            return Err("The backup folder changed. Reopen the confirmation and try again.".into());
        }
        for game in &self.settings.games {
            let files = clean(&game.saves).unwrap_or_else(|_| game.saves.clone());
            if backup::overlaps(&files, selected) {
                return Err("The selected backup folder overlaps a game's original saves.".into());
            }
        }
        Ok(selected)
    }

    fn remove_game(&mut self, id: Uuid, folder: &Path) -> Result<usize> {
        let game = self.game(id)?;
        let root = self.checked_backup_folder(folder)?;
        let count = backup::delete_library_backups(root, std::slice::from_ref(game))?;
        // Only remove the per-game container if nothing else is stored in it.
        let _ = fs::remove_dir(backup::game_folder(root, game));
        let mut settings = self.settings.clone();
        settings.games.retain(|game| game.id != id);
        self.save(settings).map_err(|error| {
            format!("The backup cleanup completed, but the game is still tracked: {error}")
        })?;
        self.runtime.remove(&id);
        Ok(count)
    }

    pub fn configure_default(&mut self, documents: Option<PathBuf>, local: PathBuf) {
        if self.settings.root.is_some() {
            return;
        }
        for parent in documents.into_iter().chain([local]) {
            if parent.to_string_lossy().starts_with(r"\\") {
                continue;
            }
            let folder = parent.join("GameSave Backups");
            if fs::create_dir_all(&folder).is_ok() && self.select_folder(&folder).is_ok() {
                break;
            }
        }
    }

    fn select_folder(&mut self, folder: &Path) -> Result<()> {
        let folder = clean(folder)?;
        backup::plain_folder(&folder)?;
        if self
            .settings
            .games
            .iter()
            .any(|game| backup::overlaps(&folder, &game.saves))
        {
            return Err(
                "Choose a backup folder separate from the tracked games' original saves.".into(),
            );
        }
        if self
            .path
            .parent()
            .is_some_and(|data| backup::overlaps(&folder, data))
        {
            return Err("Choose a backup folder outside GameSave's settings folder.".into());
        }
        let marker = folder.join(".gamesave-library.json");
        let key = if marker.exists() {
            backup::read_json(&marker)?
        } else {
            let key = Uuid::new_v4();
            backup::atomic_json(&marker, &key)?;
            key
        };
        let mut settings = self.settings.clone();
        settings.root = Some(folder);
        settings.drive_key = Some(key);
        self.save(settings)?;
        for watch in self.runtime.values_mut() {
            watch.due = Some(Instant::now());
        }
        Ok(())
    }

    fn tick(&mut self) -> Result<bool> {
        let names = processes()?;
        let mut changed = false;
        for game in &self.settings.games {
            let watch = self.runtime.entry(game.id).or_default();
            let running = is_running(game, &names);
            if running != watch.running {
                watch.running = running;
                changed = true;
                if !running {
                    watch.due = Some(Instant::now() + Duration::from_secs(4));
                }
            }
            if !running && watch.due.is_some_and(|due| due <= Instant::now()) {
                match root(&self.settings)
                    .and_then(|root| backup::capture(root, game, "automatic", String::new()))
                {
                    Ok(item) => {
                        changed |= item.is_some() || watch.issue.is_some();
                        watch.issue = None;
                        watch.due = None;
                    }
                    Err(error) => {
                        changed |= watch.issue.as_ref() != Some(&error);
                        watch.issue = Some(error);
                        watch.due = Some(Instant::now() + Duration::from_secs(15));
                    }
                }
            }
        }
        Ok(changed)
    }
}

pub fn monitor(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(2));
        let state = app.state::<Mutex<Store>>();
        let changed = state
            .lock()
            .ok()
            .and_then(|mut store| store.tick().ok())
            .unwrap_or(false);
        if changed {
            let _ = app.emit("library-changed", ());
        }
    });
}

#[tauri::command]
pub async fn view(store: Shared<'_>) -> Result<View> {
    let store = store.lock().map_err(describe)?;
    Ok(View {
        settings: store.settings.clone(),
        running: store
            .runtime
            .iter()
            .filter_map(|(id, watch)| watch.running.then_some(*id))
            .collect(),
        issues: store
            .runtime
            .iter()
            .filter_map(|(id, watch)| watch.issue.as_ref().map(|text| (*id, text.clone())))
            .collect(),
        ready: root(&store.settings).is_ok(),
    })
}

#[tauri::command]
pub async fn pick(executable: bool) -> Option<PathBuf> {
    let picker = rfd::AsyncFileDialog::new();
    let handle = if executable {
        picker
            .add_filter("Windows game executable", &["exe"])
            .pick_file()
            .await
    } else {
        picker.pick_folder().await
    };
    handle.map(|file| file.path().to_owned())
}

#[tauri::command]
pub async fn suggest(app: tauri::AppHandle, exe: PathBuf) -> Option<(String, PathBuf)> {
    let name = exe.file_name()?.to_str()?.to_ascii_lowercase();
    let docs = app.path().document_dir().ok()?;
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from)?;
    let (title, path) = match name.as_str() {
        "rdr2.exe" => (
            "Red Dead Redemption 2",
            docs.join("Rockstar Games/Red Dead Redemption 2/Profiles"),
        ),
        "stardew valley.exe" => ("Stardew Valley", roaming.join("StardewValley/Saves")),
        "cyberpunk2077.exe" => (
            "Cyberpunk 2077",
            app.path()
                .home_dir()
                .ok()?
                .join("Saved Games/CD Projekt Red/Cyberpunk 2077"),
        ),
        "hades.exe" => ("Hades", docs.join("Saved Games/Hades")),
        "witcher3.exe" => ("The Witcher 3", docs.join("The Witcher 3/gamesaves")),
        "balatro.exe" => ("Balatro", roaming.join("Balatro")),
        "palworld-win64-shipping.exe" => ("Palworld", local.join("Pal/Saved/SaveGames")),
        _ => return None,
    };
    path.is_dir().then(|| (title.into(), path))
}

fn clean(path: &Path) -> Result<PathBuf> {
    let resolved = fs::canonicalize(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            format!("Windows cannot find {}. Check that the drive is connected and choose the current path.", path.display())
        } else {
            format!("Cannot open {}: {error}", path.display())
        }
    })?;
    let value = resolved
        .to_str()
        .ok_or("Use a folder with a Unicode name.")?;
    if value.starts_with(r"\\?\UNC\") {
        return Err("Choose a folder on a local or removable drive.".into());
    }
    Ok(PathBuf::from(value.strip_prefix(r"\\?\").unwrap_or(value)))
}

#[tauri::command]
pub async fn set_root(store: Shared<'_>, folder: PathBuf) -> Result<()> {
    store.lock().map_err(describe)?.select_folder(&folder)
}

#[tauri::command]
pub async fn add(store: Shared<'_>, name: String, exe: PathBuf, saves: PathBuf) -> Result<Uuid> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err("Enter a game name up to 100 characters.".into());
    }
    let exe = clean(&exe)?;
    if !exe.is_file()
        || !exe
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Err("Choose a Windows game executable.".into());
    }
    backup::plain_folder(&saves)?;
    let saves = clean(&saves)?;
    if saves.parent().is_none() || exe.starts_with(&saves) {
        return Err("Choose the dedicated save folder, separate from the executable.".into());
    }
    let mut store = store.lock().map_err(describe)?;
    let backup_root = root(&store.settings)?;
    if backup::overlaps(&saves, backup_root) {
        return Err(format!("{} is the backup library (or overlaps it). In Save folder, choose the original game saves. GameSave puts the backups in their own folder automatically.", backup_root.display()));
    }
    if store
        .path
        .parent()
        .is_some_and(|data| backup::overlaps(&saves, data))
    {
        return Err(
            "Choose the game's original save folder outside GameSave's settings folder.".into(),
        );
    }
    if let Some(other) = store
        .settings
        .games
        .iter()
        .find(|other| backup::overlaps(&other.saves, &saves))
    {
        return Err(format!("The selected original save folder overlaps {} at {}. Choose the specific save subfolder for this game. Both games can use the same backup library.", other.name, other.saves.display()));
    }
    let id = Uuid::new_v4();
    let game = Game {
        id,
        name: name.into(),
        exe,
        saves,
    };
    let destination = backup::game_folder(backup_root, &game);
    fs::create_dir(&destination)
        .map_err(|error| format!("Cannot create {}: {error}", destination.display()))?;
    let mut settings = store.settings.clone();
    settings.games.push(game.clone());
    store.save(settings)?;
    let running = is_running(&game, &processes().unwrap_or_default());
    store.runtime.insert(
        id,
        Watch {
            running,
            due: Some(Instant::now()),
            issue: None,
        },
    );
    Ok(id)
}

#[tauri::command]
pub async fn timeline(store: Shared<'_>, game: Uuid) -> Result<Vec<Entry>> {
    let store = store.lock().map_err(describe)?;
    Ok(backup::history(root(&store.settings)?, store.game(game)?)?
        .into_iter()
        .map(Entry::from)
        .collect())
}

#[tauri::command]
pub async fn capture(store: Shared<'_>, game: Uuid, label: Option<String>) -> Result<bool> {
    let mut store = store.lock().map_err(describe)?;
    let label = label
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    if label
        .as_ref()
        .is_some_and(|name| name.chars().count() > 100)
    {
        return Err("Checkpoint names can be up to 100 characters.".into());
    }
    let kind = if label.is_some() {
        "checkpoint"
    } else {
        "manual"
    };
    let result = backup::capture(
        root(&store.settings)?,
        store.game(game)?,
        kind,
        label.unwrap_or_default(),
    )?;
    if let Some(watch) = store.runtime.get_mut(&game) {
        watch.issue = None;
    }
    Ok(result.is_some())
}

#[tauri::command]
pub async fn restore(store: Shared<'_>, game: Uuid, snapshot: Uuid) -> Result<()> {
    let store = store.lock().map_err(describe)?;
    let game = store.game(game)?;
    let root = root(&store.settings)?;
    let item = backup::history(root, game)?
        .into_iter()
        .find(|item| item.id == snapshot)
        .ok_or("That backup could not be found.")?;
    backup::restore(root, game, &item, || {
        if is_running(game, &processes()?) {
            return Err("Close the game before restoring.".into());
        }
        Ok(())
    })
}

#[tauri::command]
pub async fn open_root(store: Shared<'_>) -> Result<()> {
    let store = store.lock().map_err(describe)?;
    open_folder(root(&store.settings)?)
}

#[tauri::command]
pub async fn open_game_folder(store: Shared<'_>, game: Uuid, original: bool) -> Result<()> {
    let store = store.lock().map_err(describe)?;
    let game = store.game(game)?;
    if original {
        return open_folder(&game.saves);
    }
    let path = backup::game_folder(root(&store.settings)?, game);
    match fs::create_dir(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(format!("Cannot open {}: {error}", path.display())),
    }
    open_folder(&path)
}

fn open_folder(path: &Path) -> Result<()> {
    backup::plain_folder(path)?;
    std::process::Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map_err(describe)?;
    Ok(())
}

#[tauri::command]
pub async fn delete_backups(
    store: Shared<'_>,
    folder: PathBuf,
    confirmation: String,
) -> Result<usize> {
    if confirmation != "DELETE" {
        return Err("Type DELETE to confirm.".into());
    }
    let mut store = store.lock().map_err(describe)?;
    let selected = store.checked_backup_folder(&folder)?;
    let count = backup::delete_library_backups(selected, &store.settings.games)?;
    if count != 0 {
        for watch in store.runtime.values_mut() {
            watch.due = None;
            watch.issue = None;
        }
    }
    Ok(count)
}

#[tauri::command]
pub async fn remove_game(store: Shared<'_>, game: Uuid, folder: PathBuf) -> Result<usize> {
    store.lock().map_err(describe)?.remove_game(game, &folder)
}

#[tauri::command]
pub async fn window_action(window: tauri::WebviewWindow, action: String) -> Result<bool> {
    use tauri::Error;
    let operation: std::result::Result<(), Error> = match action.as_str() {
        "fullscreen" => window.set_fullscreen(!window.is_fullscreen().map_err(describe)?),
        "exit-fullscreen" => window.set_fullscreen(false),
        "minimize" => window.minimize(),
        "maximize" if window.is_maximized().map_err(describe)? => window.unmaximize(),
        "maximize" => window.maximize(),
        "hide" => window.hide(),
        _ => return Err("Unknown window action.".into()),
    };
    operation.map_err(describe)?;
    window.is_fullscreen().map_err(describe)
}

#[tauri::command]
pub async fn open_profile(profile: String) -> Result<()> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let url = match profile.as_str() {
        "github" => "https://github.com/umarmahtab",
        "linkedin" => "https://www.linkedin.com/in/umar-mahtab-607861325/",
        _ => return Err("Unknown profile.".into()),
    };
    let url: Vec<u16> = url.encode_utf16().chain([0]).collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    if result as isize <= 32 {
        return Err("Windows could not open your browser.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    #[test]
    fn creates_a_default_library_and_preserves_a_custom_location() {
        let fixture = std::env::temp_dir().join(format!("gamesave-default-{}", Uuid::new_v4()));
        let settings = fixture.join("data");
        let docs = fixture.join("Documents");
        let local = fixture.join("Local");
        let custom = fixture.join("Custom");
        fs::create_dir_all(&settings).unwrap();
        fs::create_dir(&custom).unwrap();
        let mut store = Store::load(settings.join("settings.json")).unwrap();
        store.configure_default(Some(docs.clone()), local.clone());
        assert_eq!(
            root(&store.settings).unwrap(),
            clean(&docs.join("GameSave Backups")).unwrap()
        );
        store.select_folder(&custom).unwrap();
        store.configure_default(Some(docs), local);
        assert_eq!(root(&store.settings).unwrap(), clean(&custom).unwrap());
        let _ = fs::remove_dir_all(fixture);
    }

    #[test]
    fn removing_a_game_deletes_only_its_backups_and_stops_tracking_it() {
        let fixture = std::env::temp_dir().join(format!("gamesave-remove-{}", Uuid::new_v4()));
        let root = fixture.join("backups");
        fs::create_dir_all(&root).unwrap();
        let root = clean(&root).unwrap();
        let key = Uuid::new_v4();
        let marker = root.join(".gamesave-library.json");
        backup::atomic_json(&marker, &key).unwrap();

        let games: Vec<_> = ["Remove", "Keep"]
            .into_iter()
            .map(|name| {
                let saves = fixture.join(name);
                fs::create_dir(&saves).unwrap();
                fs::write(saves.join("slot.dat"), name).unwrap();
                let exe = fixture.join(format!("{name}.exe"));
                fs::write(&exe, "fixture").unwrap();
                let game = Game {
                    id: Uuid::new_v4(),
                    name: name.into(),
                    exe,
                    saves,
                };
                backup::capture(&root, &game, "manual", String::new()).unwrap();
                game
            })
            .collect();
        backup::capture(&root, &games[0], "checkpoint", "Pinned".into()).unwrap();
        assert!(backup::game_folder(&root, &games[0])
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("Remove ["));
        // Existing ID-only folders are still valid and can be used without moving any saves.
        fs::rename(
            backup::game_folder(&root, &games[1]),
            root.join(games[1].id.to_string()),
        )
        .unwrap();
        let path = fixture.join("settings.json");
        let mut store = Store::load(path.clone()).unwrap();
        store
            .save(Settings {
                root: Some(root.clone()),
                drive_key: Some(key),
                games: games.clone(),
            })
            .unwrap();
        store.runtime.insert(games[0].id, Watch::default());

        let detached = fixture.join("detached-drive");
        fs::rename(&root, &detached).unwrap();
        let unavailable = store.remove_game(games[0].id, &root).unwrap_err();
        assert!(
            unavailable.contains("Reconnect the backup drive"),
            "{unavailable}"
        );
        assert!(store.game(games[0].id).is_ok());
        fs::rename(&detached, &root).unwrap();

        assert!(store.remove_game(games[0].id, &fixture).is_err());
        backup::atomic_json(&marker, &Uuid::new_v4()).unwrap();
        assert!(store.remove_game(games[0].id, &root).is_err());
        assert_eq!(backup::history(&root, &games[0]).unwrap().len(), 2);
        backup::atomic_json(&marker, &key).unwrap();
        // Simulate a previous cleanup being interrupted just before removing an empty snapshot directory.
        let empty = backup::game_folder(&root, &games[0]).join(Uuid::new_v4().to_string());
        fs::create_dir(&empty).unwrap();
        assert_eq!(store.remove_game(games[0].id, &root).unwrap(), 2);
        assert!(store.game(games[0].id).is_err());
        assert!(!store.runtime.contains_key(&games[0].id));
        assert!(backup::history(&root, &games[0]).unwrap().is_empty());
        assert_eq!(backup::history(&root, &games[1]).unwrap().len(), 1);
        assert_eq!(
            fs::read_to_string(games[0].saves.join("slot.dat")).unwrap(),
            "Remove"
        );
        assert!(games[0].exe.is_file());
        let reopened = Store::load(path).unwrap();
        assert!(reopened.game(games[0].id).is_err());
        assert!(reopened.game(games[1].id).is_ok());
        let _ = fs::remove_dir_all(fixture);
    }

    #[test]
    fn queues_a_backup_after_exit_and_recovers_when_the_drive_returns() {
        let fixture = std::env::temp_dir().join(format!("gamesave-monitor-{}", Uuid::new_v4()));
        let saves = fixture.join("saves");
        let root = fixture.join("backups");
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("slot.dat"), b"progress").unwrap();
        let process_name = format!("gamesave-fixture-{}.exe", Uuid::new_v4());
        let exe = fixture.join(process_name);
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        fs::copy(windows.join("System32/ping.exe"), &exe).unwrap();
        let mut process = std::process::Command::new(&exe)
            .args(["-n", "30", "127.0.0.1"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let game = Game {
            id: Uuid::new_v4(),
            name: "Fixture".into(),
            exe,
            saves,
        };
        let key = Uuid::new_v4();
        let mut store = Store::load(fixture.join("settings.json")).unwrap();
        store.settings = Settings {
            root: Some(root.clone()),
            drive_key: Some(key),
            games: vec![game.clone()],
        };
        let first_tick = store.tick();
        let _ = process.kill();
        process.wait().unwrap();
        assert!(first_tick.unwrap());
        assert!(store.runtime[&game.id].running);
        assert!(store.tick().unwrap());
        let watch = store.runtime.get_mut(&game.id).unwrap();
        assert!(watch.due.unwrap() > Instant::now());
        watch.due = Some(Instant::now());
        assert!(store.tick().unwrap());
        assert!(store.runtime[&game.id].issue.is_some());

        fs::create_dir(&root).unwrap();
        backup::atomic_json(&root.join(".gamesave-library.json"), &key).unwrap();
        store.runtime.get_mut(&game.id).unwrap().due = Some(Instant::now());
        assert!(store.tick().unwrap());
        assert!(store.runtime[&game.id].issue.is_none());
        assert_eq!(backup::history(&root, &game).unwrap().len(), 1);
        let _ = fs::remove_dir_all(fixture);
    }
}
