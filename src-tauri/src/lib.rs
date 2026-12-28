mod commands;
pub mod engine;

use tauri::Manager;

use engine::{Engine, SearchPaths};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            app.manage(Engine::open(data_dir, SearchPaths::system()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::diagnose,
            commands::set_ffmpeg_path,
            commands::set_whisper_model_path,
            commands::create_project,
            commands::create_project_from_url,
            commands::cancel_import,
            commands::set_reference,
            commands::last_project,
            commands::check_clip,
            commands::add_clip,
            commands::update_clip,
            commands::delete_clip,
            commands::read_clips_file,
            commands::import_clips,
            commands::export_clips,
            commands::set_destination,
            commands::generate_clip,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
