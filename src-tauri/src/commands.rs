//! Thin layer between the interface and the engine. It contains no business rule.

use std::path::PathBuf;

use tauri::State;

use crate::engine::{Diagnostic, Engine, Project, ProjectError};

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
pub async fn last_project(engine: State<'_, Engine>) -> Result<Option<Project>, ProjectError> {
    engine.last_project()
}

fn not_saved(error: std::io::Error) -> String {
    format!("L'emplacement choisi n'a pas pu être enregistré : {error}")
}
