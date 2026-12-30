mod commands;
pub mod engine;

use std::time::Duration;

use tauri::Manager;

use engine::{Engine, SearchPaths};

/// How long the generation has to stop when the application is closed.
const CLOSING_TIMEOUT: Duration = Duration::from_secs(3);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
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
            commands::download_whisper_model,
            commands::cancel_model_download,
            commands::create_project,
            commands::create_project_from_url,
            commands::cancel_import,
            commands::last_project,
            commands::list_projects,
            commands::open_project,
            commands::rename_project,
            commands::delete_project,
            commands::check_project,
            commands::replace_source,
            commands::check_clip,
            commands::add_clip,
            commands::update_clip,
            commands::delete_clip,
            commands::read_clips_file,
            commands::import_clips,
            commands::clips_prompt,
            commands::export_clips,
            commands::set_destination,
            commands::set_framing,
            commands::set_framing_mode,
            commands::set_gaming,
            commands::correct_framing,
            commands::move_framing_change,
            commands::reset_framing,
            commands::cancel_correction,
            commands::set_subtitles,
            commands::set_intro,
            commands::list_fonts,
            commands::import_font,
            commands::read_transcript_file,
            commands::import_transcript,
            commands::remove_transcript,
            commands::analyse_clip,
            commands::cancel_analysis,
            commands::framing_preview,
            commands::generate_clips,
            commands::cancel_clip,
            commands::cancel_all_clips,
            commands::project_measures,
            commands::follow_jobs,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                let engine = app.state::<Engine>();
                let importing = engine.cancel_import();
                tauri::async_runtime::block_on(async {
                    // The application must close even if a disk no longer answers.
                    let _ =
                        tokio::time::timeout(CLOSING_TIMEOUT, engine.interrupt_generation()).await;
                });
                if importing {
                    // Leaves the import the time to stop yt-dlp and to delete its file.
                    std::thread::sleep(Duration::from_millis(300));
                }
            }
        });
}
