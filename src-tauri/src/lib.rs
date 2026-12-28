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
            app.manage(commands::JobsFollower::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::diagnose,
            commands::set_ffmpeg_path,
            commands::set_whisper_model_path,
            commands::create_project,
            commands::create_project_from_url,
            commands::cancel_import,
            commands::last_project,
            commands::list_projects,
            commands::open_project,
            commands::check_project,
            commands::replace_source,
            commands::check_clip,
            commands::add_clip,
            commands::update_clip,
            commands::delete_clip,
            commands::read_clips_file,
            commands::import_clips,
            commands::export_clips,
            commands::set_destination,
            commands::set_framing,
            commands::set_subtitles,
            commands::read_transcript_file,
            commands::import_transcript,
            commands::remove_transcript,
            commands::generate_clips,
            commands::follow_jobs,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event
                && app.state::<Engine>().cancel_import()
            {
                // Leaves the import the time to stop yt-dlp and to delete its file.
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        });
}
