# GameSave

[![Download GameSave for Windows](https://img.shields.io/badge/Download%20for%20Windows-Releases-7052C7?style=for-the-badge&logo=github&logoColor=white)](https://github.com/umarmahtab/GameSave/releases)

GameSave is a Windows desktop app that automatically backs up your PC game saves when you finish playing. Keep a history of your progress, make a named checkpoint before trying a mod, or restore an earlier save after a reinstall. Backups and settings stay on your PC or the drive you choose. GameSave works entirely offline.

**Version 1.0.0** is the first release. The features listed below are implemented and ready to use, though you may still run into bugs or game-specific quirks. Bug reports and pull requests are welcome.

![GameSave showing an automatic backup for Red Dead Redemption 2](docs/gamesave-screenshot.png)

## Features

- **Automatic backups.** Keep GameSave running in the system tray. It creates a backup after a tracked game closes and skips duplicate snapshots when the save files are unchanged.
- **Manual backups and named checkpoints.** Select **Back up now** for an instant snapshot, or create a named checkpoint from the app or tray. Both appear in the game's timeline.
- **Verified restores.** GameSave checks the selected backup and saves a copy of the current save folder, if it exists, before replacing its contents.
- **Save folder suggestions.** GameSave can suggest existing save folders for recognized games, including Red Dead Redemption 2, Stardew Valley, and Cyberpunk 2077. You can select a folder manually for other games.
- **Flexible storage.** Choose a folder on your PC or an external drive. Each snapshot contains ordinary files you can browse or copy in Explorer.

## Install or run

GameSave is built for 64-bit Windows and requires the Microsoft Edge WebView2 Runtime.

| File | How to use it |
| --- | --- |
| `GameSave-Setup-1.0.0.exe` | Run setup to install GameSave for your Windows account and add it to the Start menu. |
| `GameSave-1.0.0.exe` | Run the standalone executable directly. |

Check [GitHub Releases](https://github.com/umarmahtab/GameSave/releases) for Windows downloads. To compile a local copy, follow [Build from source](#build-from-source).

To update an installed copy, choose **Quit GameSave** from the tray and run the new installer. To uninstall, use **Settings → Apps → Installed apps → GameSave** in Windows or run `Uninstall GameSave.exe` from the installation folder. Uninstalling removes GameSave's tracking settings and keeps your backups and original saves.

## Quick start

1. Start GameSave and check **Settings → Backup storage**. The default is `Documents\GameSave Backups`, with `%LOCALAPPDATA%\GameSave Backups` as a fallback if Documents is unavailable. Keep an external drive mounted at the selected path when using it for backups.
2. Select **Add game**, choose the actual game `.exe`, and confirm the folder that contains its save files. Use a dedicated save folder because restoring replaces the entire folder.
3. Play with GameSave running. Closing its window keeps it in the tray. After you exit the game, check its timeline for the automatic backup.
4. Use **Create checkpoint** to name a snapshot. To roll back, close the game, select a snapshot in the timeline, and click **Restore**.

Use **Original saves** or **Game backups** to open either folder in Explorer. The refresh button rechecks the backup location and reloads the timeline. Press **F11** to toggle fullscreen or **Esc** to exit it.

## Manage and recover backups

Snapshots live in `<game folder>/<backup-id>/files`, with `manifest.json` beside `files`. New game folders use the game's name and a short ID. Existing ID-only folders remain readable. After reinstalling Windows, you can recover a save by copying the snapshot's files into the game's save directory while the game is closed.

- **Remove game** stops tracking that game and deletes its backups and checkpoints in the currently selected backup folder.
- **Settings → Delete all backups** deletes backups and checkpoints for tracked games in the currently selected backup folder after you type `DELETE`.

Both actions keep the original game saves.

## Build from source

Build on Windows with Node.js, Rust (MSVC), Visual Studio C++ Build Tools, and WebView2 installed. GameSave uses Rust and Tauri for the desktop app and React and Vite for the interface.

```powershell
npm install
npm run build
cargo build --release
cargo test --release
```

Run `target\release\gamesave.exe`. Once dependencies are cached and the UI is built, you can use `cargo build --offline --release`.

To package the installer, run the following from the project root.

```powershell
New-Item -ItemType Directory -Force release | Out-Null
.\installer\build.ps1 -AppPath target\release\gamesave.exe
```

## Contributing

Pull requests are welcome for bug fixes, verified save folder suggestions, UI improvements, and documentation.

- **Report a bug.** Open an [issue](https://github.com/umarmahtab/GameSave/issues/new) with your GameSave version, Windows version, the game and storefront, steps to reproduce, and what you expected to happen. If a backup failed, include whether you used an internal drive or an external one.
- **Suggest a save location.** Include the game title, storefront, executable name, and the save folder path you verified. Use placeholders such as `%USERPROFILE%` for personal paths.
- **Submit a pull request.** Fork the project, work on a branch, and open a [pull request](https://github.com/umarmahtab/GameSave/pulls) describing what changed and how you tested it. For backup or restore changes, check the affected flow with a disposable save folder and run `cargo test --release`.

Built by [Umar Mahtab](https://github.com/umarmahtab).
