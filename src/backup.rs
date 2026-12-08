use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use uuid::Uuid;
use walkdir::WalkDir;

pub type Result<T> = std::result::Result<T, String>;

pub fn describe(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn folder_error(path: &Path, error: io::Error) -> String {
    if error.kind() == io::ErrorKind::NotFound {
        format!("Folder is missing or unavailable: {}", path.display())
    } else {
        format!("Cannot access {}: {error}", path.display())
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Game {
    pub id: Uuid,
    pub name: String,
    pub exe: PathBuf,
    pub saves: PathBuf,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Snapshot {
    pub id: Uuid,
    pub game: Game,
    pub time: DateTime<Utc>,
    pub kind: String,
    pub label: String,
    pub files: BTreeMap<PathBuf, String>,
}

pub fn plain_folder(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path).map_err(|error| folder_error(path, error))?;
    if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
        return Err(format!("Select a regular folder: {}", path.display()));
    }
    Ok(())
}

pub fn atomic_json(path: &Path, data: &impl Serialize) -> Result<()> {
    let temp = path.with_extension(format!("{}.tmp", Uuid::new_v4()));
    let result = (|| {
        let mut file = File::create(&temp).map_err(describe)?;
        serde_json::to_writer_pretty(&mut file, data).map_err(describe)?;
        file.flush().map_err(describe)?;
        file.sync_all().map_err(describe)?;
        fs::rename(&temp, path).map_err(describe)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_reader(File::open(path).map_err(describe)?).map_err(describe)
}

pub fn overlaps(a: &Path, b: &Path) -> bool {
    let a = PathBuf::from(a.to_string_lossy().to_lowercase());
    let b = PathBuf::from(b.to_string_lossy().to_lowercase());
    a.starts_with(&b) || b.starts_with(&a)
}

fn scan(root: &Path, copy_to: Option<&Path>) -> Result<BTreeMap<PathBuf, String>> {
    plain_folder(root)?;
    let mut hashes = BTreeMap::new();
    for entry in WalkDir::new(root).min_depth(1) {
        let entry = entry.map_err(describe)?;
        let meta = fs::symlink_metadata(entry.path()).map_err(describe)?;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(format!(
                "Linked or redirected file: {}",
                entry.path().display()
            ));
        }
        let relative = entry.path().strip_prefix(root).map_err(describe)?;
        if meta.is_dir() {
            if let Some(dest) = copy_to {
                fs::create_dir(dest.join(relative)).map_err(describe)?;
            }
        } else {
            let mut input = File::open(entry.path()).map_err(describe)?;
            let mut hash = Sha256::new();
            if let Some(dest) = copy_to {
                let mut output = File::options()
                    .create_new(true)
                    .write(true)
                    .open(dest.join(relative))
                    .map_err(describe)?;
                io::copy(&mut input, &mut CopyAndHash(&mut output, &mut hash)).map_err(describe)?;
                output.sync_all().map_err(describe)?;
            } else {
                io::copy(&mut input, &mut hash).map_err(describe)?;
            }
            hashes.insert(relative.to_owned(), format!("{:x}", hash.finalize()));
        }
    }
    Ok(hashes)
}

struct CopyAndHash<'a>(&'a mut File, &'a mut Sha256);

impl Write for CopyAndHash<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let written = self.0.write(data)?;
        self.1.update(&data[..written]);
        Ok(written)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

pub fn game_folder(root: &Path, game: &Game) -> PathBuf {
    let legacy = root.join(game.id.to_string());
    match fs::symlink_metadata(&legacy) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        _ => return legacy,
    }
    let safe: String = game
        .name
        .chars()
        .take(55)
        .map(|character| {
            if character.is_control() || ".<>:\"/\\|?*".contains(character) {
                '_'
            } else {
                character
            }
        })
        .collect();
    let title = safe.trim_matches(|character: char| character.is_whitespace() || character == '.');
    let title = if title.is_empty() { "Game" } else { title };
    // The ID keeps multiple games with the same display name in separate folders.
    let id = game.id.simple().to_string();
    root.join(format!("{title} [{}]", &id[..12]))
}

pub fn history(root: &Path, game: &Game) -> Result<Vec<Snapshot>> {
    plain_folder(root).map_err(|_| "Waiting for backup drive or folder.".to_owned())?;
    let folder = game_folder(root, game);
    match fs::symlink_metadata(&folder) {
        Ok(_) => plain_folder(&folder)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(describe(error)),
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(&folder).map_err(|error| folder_error(&folder, error))? {
        let path = entry.map_err(describe)?.path();
        let Ok(id) = Uuid::parse_str(&path.file_name().unwrap_or_default().to_string_lossy())
        else {
            continue;
        };
        plain_folder(&path)?;
        let manifest = path.join("manifest.json");
        let file = match File::open(&manifest) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // The folder may be left empty by an interrupted deletion.
                let mut entries =
                    fs::read_dir(&path).map_err(|error| folder_error(&path, error))?;
                if entries.next().is_none() {
                    continue;
                }
                return Err(format!(
                    "A backup is missing its manifest: {}",
                    path.display()
                ));
            }
            Err(error) => return Err(format!("Cannot open {}: {error}", manifest.display())),
        };
        let item: Snapshot = serde_json::from_reader(file)
            .map_err(|error| format!("Cannot read {}: {error}", manifest.display()))?;
        if item.id != id || item.game.id != game.id {
            return Err("Backup manifest does not match its folder.".into());
        }
        items.push(item);
    }
    items.sort_by_key(|item| std::cmp::Reverse(item.time));
    Ok(items)
}

pub fn delete_library_backups(root: &Path, games: &[Game]) -> Result<usize> {
    let mut targets = Vec::new();
    for game in games {
        let container = game_folder(root, game);
        for item in history(root, game)? {
            let folder = container.join(item.id.to_string());
            let files = folder.join("files");
            for entry in fs::read_dir(&folder).map_err(|error| folder_error(&folder, error))? {
                let entry = entry.map_err(describe)?;
                if entry.file_name() != "manifest.json" && entry.file_name() != "files" {
                    return Err(format!(
                        "Unexpected file in backup folder: {}",
                        entry.path().display()
                    ));
                }
                if fs::symlink_metadata(entry.path())
                    .map_err(describe)?
                    .file_attributes()
                    & 0x400
                    != 0
                {
                    return Err("A backup contains a linked or redirected entry.".into());
                }
            }
            if files.exists() {
                plain_folder(&files)?;
                for entry in WalkDir::new(&files).min_depth(1) {
                    let entry = entry.map_err(describe)?;
                    let meta = fs::symlink_metadata(entry.path()).map_err(describe)?;
                    let relative = entry.path().strip_prefix(&files).map_err(describe)?;
                    if meta.file_attributes() & 0x400 != 0
                        || (meta.is_file() && !item.files.contains_key(relative))
                    {
                        return Err(format!(
                            "Unexpected file in backup: {}",
                            entry.path().display()
                        ));
                    }
                }
            }
            targets.push((folder, files));
        }
    }

    for (index, (folder, files)) in targets.iter().enumerate() {
        let result = (|| -> io::Result<()> {
            match fs::remove_dir_all(files) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            fs::remove_file(folder.join("manifest.json"))?;
            fs::remove_dir(folder)
        })();
        result.map_err(|error| {
            format!(
                "Removed {index} complete backups before an error. {}",
                folder_error(folder, error)
            )
        })?;
    }
    Ok(targets.len())
}

pub fn capture(root: &Path, game: &Game, kind: &str, label: String) -> Result<Option<Snapshot>> {
    let previous = history(root, game)?;
    let original = scan(&game.saves, None)?;
    if kind == "automatic" && previous.first().is_some_and(|item| item.files == original) {
        return Ok(None);
    }
    if original.is_empty() && kind != "before_restore" {
        return Err("The save folder has no files yet.".into());
    }
    let item = Snapshot {
        id: Uuid::new_v4(),
        game: game.clone(),
        time: Utc::now(),
        kind: kind.to_owned(),
        label,
        files: original,
    };
    let folder = game_folder(root, game);
    fs::create_dir_all(&folder).map_err(describe)?;
    plain_folder(&folder)?;
    let stage = folder.join(format!("{}.partial", item.id));
    fs::create_dir(&stage).map_err(|error| folder_error(&folder, error))?;
    let result = (|| {
        let files = stage.join("files");
        fs::create_dir(&files).map_err(describe)?;
        if scan(&game.saves, Some(&files))? != item.files
            || scan(&game.saves, None)? != item.files
            || scan(&files, None)? != item.files
        {
            return Err("Save files changed during backup. Try again after they settle.".into());
        }
        atomic_json(&stage.join("manifest.json"), &item)?;
        fs::rename(&stage, folder.join(item.id.to_string())).map_err(describe)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result.map(|_| Some(item))
}

pub fn restore(
    root: &Path,
    game: &Game,
    item: &Snapshot,
    check_closed: impl Fn() -> Result<()>,
) -> Result<()> {
    check_closed()?;
    let parent = game
        .saves
        .parent()
        .ok_or("Select a dedicated save folder.")?;
    let id = Uuid::new_v4();
    let stage = parent.join(format!(".gamesave-{id}.restore"));
    let old = parent.join(format!(".gamesave-{id}.previous"));
    let source = game_folder(root, game)
        .join(item.id.to_string())
        .join("files");
    fs::create_dir(&stage).map_err(|error| folder_error(parent, error))?;
    let result = (|| {
        if scan(&source, Some(&stage))? != item.files || scan(&stage, None)? != item.files {
            return Err("Backup verification failed. Your current saves were preserved.".into());
        }
        check_closed()?;
        let current = match fs::symlink_metadata(&game.saves) {
            Ok(_) => capture(root, game, "before_restore", "Before restore".into())?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(describe(error)),
        };
        check_closed()?;
        if let Some(current) = &current {
            if scan(&game.saves, None)? != current.files {
                return Err(
                    "Current saves changed during restore. Try again with the game closed.".into(),
                );
            }
            fs::rename(&game.saves, &old).map_err(describe)?;
        }
        if let Err(error) = fs::rename(&stage, &game.saves) {
            if current.is_some() && fs::rename(&old, &game.saves).is_err() {
                return Err(format!(
                    "Restore interrupted. Current saves are at {}",
                    old.display()
                ));
            }
            return Err(describe(error));
        }
        if current.is_some() {
            let _ = fs::remove_dir_all(&old);
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_skips_duplicates_and_preserves_the_save_before_restore() {
        let workspace = std::env::temp_dir().join(format!("gamesave-test-{}", Uuid::new_v4()));
        let root = workspace.join("backups");
        let saves = workspace.join("saves");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir(&saves).unwrap();
        let save = saves.join("slot.dat");
        let game = Game {
            id: Uuid::new_v4(),
            name: "Test Game".into(),
            exe: workspace.join("test.exe"),
            saves,
        };
        fs::write(&save, "first session").unwrap();
        let first = capture(&root, &game, "automatic", String::new())
            .unwrap()
            .unwrap();
        assert!(capture(&root, &game, "automatic", String::new())
            .unwrap()
            .is_none());

        fs::write(&save, "second session").unwrap();
        fs::write(game.saves.join("second-slot.dat"), "extra").unwrap();
        let second = capture(&root, &game, "checkpoint", "Second".into())
            .unwrap()
            .unwrap();
        restore(&root, &game, &first, || Ok(())).unwrap();
        assert_eq!(fs::read_to_string(&save).unwrap(), "first session");
        assert!(!game.saves.join("second-slot.dat").exists());
        let recovery = history(&root, &game).unwrap().remove(0);
        assert_eq!(recovery.kind, "before_restore");
        assert_eq!(recovery.files, second.files);

        let copy = game_folder(&root, &game)
            .join(second.id.to_string())
            .join("files/slot.dat");
        fs::write(copy, "damaged").unwrap();
        assert!(restore(&root, &game, &second, || Ok(())).is_err());
        assert_eq!(fs::read_to_string(&save).unwrap(), "first session");

        let unrelated = root.join("unrelated.txt");
        fs::write(&unrelated, "leave in place").unwrap();
        let unexpected = game_folder(&root, &game)
            .join(first.id.to_string())
            .join("files/unrelated.txt");
        fs::write(&unexpected, "leave in place").unwrap();
        assert!(delete_library_backups(&root, std::slice::from_ref(&game)).is_err());
        assert_eq!(history(&root, &game).unwrap().len(), 3);
        fs::remove_file(&unexpected).unwrap();
        assert_eq!(
            delete_library_backups(&root, std::slice::from_ref(&game)).unwrap(),
            3
        );
        assert!(history(&root, &game).unwrap().is_empty());
        assert_eq!(fs::read_to_string(&unrelated).unwrap(), "leave in place");
        assert_eq!(fs::read_to_string(&save).unwrap(), "first session");
        let _ = fs::remove_dir_all(workspace);
    }
}
