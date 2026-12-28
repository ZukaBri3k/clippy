//! Thin layer between the interface and the engine. It contains no business rule.

use std::path::PathBuf;

use tauri::State;
use tauri::ipc::Channel;

use crate::engine::{
    ClipDraft, Diagnostic, Engine, ImportMode, ImportProgress, Project, ProjectError,
};

#[tauri::command]
pub async fn diagnose(engine: State<'_, Engine>) -> Result<Diagnostic, String> {
    Ok(engine.diagnose().await)
}

#[tauri::command]
pub async fn set_ffmpeg_path(
    engine: State<'_, Engine>,
    path: Option<PathBuf>,
) -> Result<Diagnostic, String> {
    engine.set_ffmpeg_path(path).map_err(not_saved)?;
    Ok(engine.diagnose().await)
}

#[tauri::command]
pub async fn set_whisper_model_path(
    engine: State<'_, Engine>,
    path: Option<PathBuf>,
) -> Result<Diagnostic, String> {
    engine.set_whisper_model_path(path).map_err(not_saved)?;
    Ok(engine.diagnose().await)
}

#[tauri::command]
pub async fn create_project(
    engine: State<'_, Engine>,
    path: PathBuf,
) -> Result<Project, ProjectError> {
    engine.create_project(&path).await
}

#[tauri::command]
pub async fn create_project_from_url(
    engine: State<'_, Engine>,
    address: String,
    on_progress: Channel<ImportProgress>,
) -> Result<Project, ProjectError> {
    engine
        .create_project_from_url(&address, |progress| {
            // Only fails when the window is gone: nobody is left to be told.
            let _ = on_progress.send(progress);
        })
        .await
}

#[tauri::command]
pub async fn cancel_import(engine: State<'_, Engine>) -> Result<(), ()> {
    engine.cancel_import();
    Ok(())
}

#[tauri::command]
pub async fn set_reference(
    engine: State<'_, Engine>,
    project_id: String,
    link: String,
) -> Result<Project, ProjectError> {
    engine.set_reference(&project_id, &link)
}

#[tauri::command]
pub async fn last_project(engine: State<'_, Engine>) -> Result<Option<Project>, ProjectError> {
    engine.last_project()
}

#[tauri::command]
pub async fn add_clip(
    engine: State<'_, Engine>,
    project_id: String,
    draft: ClipDraft,
) -> Result<Project, ProjectError> {
    engine.add_clip(&project_id, draft)
}

#[tauri::command]
pub async fn update_clip(
    engine: State<'_, Engine>,
    project_id: String,
    clip_id: String,
    draft: ClipDraft,
) -> Result<Project, ProjectError> {
    engine.update_clip(&project_id, &clip_id, draft)
}

#[tauri::command]
pub async fn delete_clip(
    engine: State<'_, Engine>,
    project_id: String,
    clip_id: String,
) -> Result<Project, ProjectError> {
    engine.delete_clip(&project_id, &clip_id)
}

#[tauri::command]
pub async fn read_clips_file(
    engine: State<'_, Engine>,
    path: PathBuf,
) -> Result<String, ProjectError> {
    engine.read_clips_file(&path)
}

#[tauri::command]
pub async fn import_clips(
    engine: State<'_, Engine>,
    project_id: String,
    json: String,
    mode: ImportMode,
) -> Result<Project, ProjectError> {
    engine.import_clips(&project_id, &json, mode)
}

#[tauri::command]
pub async fn export_clips(
    engine: State<'_, Engine>,
    project_id: String,
    path: PathBuf,
) -> Result<(), ProjectError> {
    engine.export_clips(&project_id, &path)
}

fn not_saved(error: std::io::Error) -> String {
    format!("L'emplacement choisi n'a pas pu être enregistré : {error}")
}
