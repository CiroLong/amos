use tauri::Manager;

pub mod analytics;
pub mod aggregator;
pub mod commands;
pub mod collector;
pub mod domain;
pub mod pricing;
pub mod scanner;
pub mod state;
pub mod storage;
pub mod tray;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let state = state::AppState::new(app.path().app_data_dir()?)?;
            let scanner = state.scanner.clone();
            app.manage(state);
            tray::setup_background_app(app);
            tray::setup_main_window_auto_hide(app);
            tray::setup_tray(app)?;
            tauri::async_runtime::spawn(async move {
                let _ = scanner.scan_once();
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_usage_overview,
            commands::refresh_usage,
            commands::get_scan_status,
            commands::set_collection_paused,
            commands::clear_usage_data,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Amos");
}
