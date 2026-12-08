#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backup;

use std::{fs, sync::Mutex};
use tauri::{menu::MenuBuilder, tray::TrayIconBuilder, Emitter, Manager, WindowEvent};

fn main() {
    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
        System::Threading::CreateMutexW,
    };
    let name: Vec<_> = "Local\\GameSave.Desktop"
        .encode_utf16()
        .chain([0])
        .collect();
    unsafe {
        let lock = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if lock.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
    }
    let result = tauri::Builder::default()
        .setup(|app| {
            let path = app.path().app_local_data_dir()?;
            fs::create_dir_all(&path)?;
            let mut store = self::app::Store::load(path.join("settings.json"))
                .map_err(std::io::Error::other)?;
            if let Ok(local) = app.path().local_data_dir() {
                store.configure_default(app.path().document_dir().ok(), local);
            }
            app.manage(Mutex::new(store));
            let menu = MenuBuilder::new(app)
                .text("open", "Open GameSave")
                .text("checkpoint", "Create checkpoint")
                .separator()
                .text("quit", "Quit GameSave")
                .build()?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("GameSave")
                .menu(&menu)
                .on_menu_event(|app, event| {
                    if event.id.as_ref() == "quit" {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            let store = app.state::<Mutex<self::app::Store>>();
                            let _guard = store.lock();
                            app.exit(0);
                        });
                    } else if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.unminimize();
                        let _ = window.set_focus();
                        if event.id.as_ref() == "checkpoint" {
                            let _ = window.emit("checkpoint", ());
                        }
                    }
                })
                .build(app)?;
            self::app::monitor(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            app::view,
            app::pick,
            app::suggest,
            app::set_root,
            app::add,
            app::timeline,
            app::capture,
            app::restore,
            app::open_root,
            app::open_game_folder,
            app::delete_backups,
            app::remove_game,
            app::window_action,
            app::open_profile
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        rfd::MessageDialog::new()
            .set_title("GameSave could not start")
            .set_description(error.to_string())
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}
