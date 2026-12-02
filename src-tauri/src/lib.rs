//! Catail Launcher: the studio's apps in one window. Installs, opens, updates and removes them;
//! each app still works on its own, and the launcher is never required.

// The Store build leaves installing to the Store, so the installer checks go unused there.
#![cfg_attr(feature = "store", allow(dead_code))]

mod bridge;
mod catalog;
mod commands;
mod detect;
#[cfg(not(feature = "store"))]
mod install;
mod releases;
mod verify;

use tauri::Manager;

pub fn run() {
    // Held while the launcher runs, like the other apps do (bridge.rs).
    let _lock = bridge::hold_lock(bridge::LAUNCHER);

    tauri::Builder::default()
        // A second launch brings the open window forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::launcher_info,
            commands::list_apps,
            commands::refresh,
            commands::open_app,
            commands::open_link,
            commands::studio_look,
            commands::announce,
            commands::install,
            commands::uninstall,
            commands::update_self,
            commands::default_install_dir,
            commands::check_install_dir,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Catail Launcher")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                #[cfg(not(feature = "store"))]
                let _ = std::fs::remove_dir_all(install::temp_dir());
            }
        });
}
