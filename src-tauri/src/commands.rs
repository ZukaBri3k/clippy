//! Thin layer between the interface and the engine. It contains no business rule.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tauri::async_runtime::JoinHandle;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use crate::engine::{
    self, ClipDraft, Diagnostic, Engine, FontChoice, Framing, FramingCorrection, FramingMode,
    FramingPreview, GamingSettings, GenerationError, ImportMode, ImportProgress, IntroSettings,
    Job, Measures, Platform, Project, ProjectCheck, ProjectError, ProjectList, SubtitleSettings,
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
pub async fn download_whisper_model(
    engine: State<'_, Engine>,
    on_progress: Channel<ImportProgress>,
) -> Result<Diagnostic, ProjectError> {
    engine
        .download_whisper_model(|progress| {
            // Only fails when the window is gone: nobody is left to be told.
            let _ = on_progress.send(progress);
        })
        .await?;
    Ok(engine.diagnose().await)
}

#[tauri::command]
pub async fn cancel_model_download(engine: State<'_, Engine>) -> Result<(), ()> {
    engine.cancel_model_download();
    Ok(())
}

#[tauri::command]
pub async fn create_project(
    app: AppHandle,
    engine: State<'_, Engine>,
    path: PathBuf,
) -> Result<Project, ProjectError> {
    let project = engine.create_project(&path).await?;
    allow_playback(&app, &project.source.path);
    Ok(project)
}

#[tauri::command]
pub async fn create_project_from_url(
    app: AppHandle,
    engine: State<'_, Engine>,
    address: String,
    on_progress: Channel<ImportProgress>,
) -> Result<Project, ProjectError> {
    let project = engine
        .create_project_from_url(&address, |progress| {
            // Only fails when the window is gone: nobody is left to be told.
            let _ = on_progress.send(progress);
        })
        .await?;
    allow_playback(&app, &project.source.path);
    Ok(project)
}

#[tauri::command]
pub async fn cancel_import(engine: State<'_, Engine>) -> Result<(), ()> {
    engine.cancel_import();
    Ok(())
}

#[tauri::command]
pub async fn last_project(
    app: AppHandle,
    engine: State<'_, Engine>,
) -> Result<Option<Project>, ProjectError> {
    let project = engine.last_project()?;
    if let Some(project) = &project {
        allow_playback(&app, &project.source.path);
    }
    Ok(project)
}

#[tauri::command]
pub async fn list_projects(
    app: AppHandle,
    engine: State<'_, Engine>,
) -> Result<ProjectList, ProjectError> {
    let list = engine.projects()?;
    // The list shows an image of each video.
    for project in &list.projects {
        allow_playback(&app, &project.source);
    }
    Ok(list)
}

#[tauri::command]
pub async fn rename_project(
    engine: State<'_, Engine>,
    project_id: String,
    title: String,
) -> Result<Project, ProjectError> {
    engine.rename_project(&project_id, &title)
}

#[tauri::command]
pub async fn delete_project(
    engine: State<'_, Engine>,
    project_id: String,
) -> Result<(), ProjectError> {
    engine.delete_project(&project_id)
}

#[tauri::command]
pub async fn open_project(
    app: AppHandle,
    engine: State<'_, Engine>,
    project_id: String,
) -> Result<Project, ProjectError> {
    let project = engine.open_project(&project_id)?;
    allow_playback(&app, &project.source.path);
    Ok(project)
}

#[tauri::command]
pub async fn check_project(
    engine: State<'_, Engine>,
    project_id: String,
) -> Result<ProjectCheck, ProjectError> {
    engine.check_project(&project_id)
}

#[tauri::command]
pub async fn replace_source(
    app: AppHandle,
    engine: State<'_, Engine>,
    project_id: String,
    path: PathBuf,
) -> Result<Project, ProjectError> {
    let project = engine.replace_source(&project_id, &path).await?;
    allow_playback(&app, &project.source.path);
    Ok(project)
}

#[tauri::command]
pub async fn check_clip(
    engine: State<'_, Engine>,
    project_id: String,
    draft: ClipDraft,
) -> Result<(), ProjectError> {
    engine.check_clip(&project_id, &draft)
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
pub fn clips_prompt(link: Option<String>, platforms: Vec<Platform>) -> String {
    engine::clips_prompt(link.as_deref(), &platforms)
}

#[tauri::command]
pub async fn export_clips(
    engine: State<'_, Engine>,
    project_id: String,
    path: PathBuf,
) -> Result<(), ProjectError> {
    engine.export_clips(&project_id, &path)
}

#[tauri::command]
pub async fn set_destination(
    engine: State<'_, Engine>,
    project_id: String,
    path: PathBuf,
) -> Result<Project, ProjectError> {
    engine.set_destination(&project_id, &path)
}

#[tauri::command]
pub async fn set_framing(
    engine: State<'_, Engine>,
    project_id: String,
    clip_ids: Vec<String>,
    framing: Framing,
) -> Result<Project, ProjectError> {
    engine.set_framing(&project_id, &clip_ids, framing)
}

#[tauri::command]
pub async fn set_framing_mode(
    engine: State<'_, Engine>,
    project_id: String,
    clip_ids: Vec<String>,
    mode: FramingMode,
    split_screen: bool,
) -> Result<Project, ProjectError> {
    engine.set_framing_mode(&project_id, &clip_ids, mode, split_screen)
}

#[tauri::command]
pub async fn set_gaming(
    engine: State<'_, Engine>,
    project_id: String,
    clip_ids: Vec<String>,
    gaming: GamingSettings,
) -> Result<Project, ProjectError> {
    engine.set_gaming(&project_id, &clip_ids, gaming)
}

#[tauri::command]
pub async fn correct_framing(
    engine: State<'_, Engine>,
    project_id: String,
    clip_id: String,
    correction: FramingCorrection,
) -> Result<Project, ProjectError> {
    engine.correct_framing(&project_id, &clip_id, correction)
}

#[tauri::command]
pub async fn move_framing_change(
    engine: State<'_, Engine>,
    project_id: String,
    clip_id: String,
    from: f64,
    to: f64,
) -> Result<Project, ProjectError> {
    engine.move_framing_change(&project_id, &clip_id, from, to)
}

#[tauri::command]
pub async fn reset_framing(
    engine: State<'_, Engine>,
    project_id: String,
    clip_id: String,
    start: f64,
) -> Result<Project, ProjectError> {
    engine.reset_framing(&project_id, &clip_id, start)
}

#[tauri::command]
pub async fn cancel_correction(
    engine: State<'_, Engine>,
    project_id: String,
    clip_id: String,
    start: f64,
) -> Result<Project, ProjectError> {
    engine.cancel_correction(&project_id, &clip_id, start)
}

#[tauri::command]
pub async fn set_subtitles(
    engine: State<'_, Engine>,
    project_id: String,
    subtitles: SubtitleSettings,
) -> Result<Project, ProjectError> {
    engine.set_subtitles(&project_id, subtitles)
}

#[tauri::command]
pub async fn set_intro(
    engine: State<'_, Engine>,
    project_id: String,
    intro: IntroSettings,
) -> Result<Project, ProjectError> {
    engine.set_intro(&project_id, intro)
}

#[tauri::command]
pub async fn list_fonts(engine: State<'_, Engine>) -> Result<Vec<FontChoice>, ()> {
    Ok(engine.fonts())
}

#[tauri::command]
pub async fn import_font(
    engine: State<'_, Engine>,
    path: PathBuf,
) -> Result<FontChoice, ProjectError> {
    engine.import_font(&path)
}

#[tauri::command]
pub async fn read_transcript_file(
    engine: State<'_, Engine>,
    path: PathBuf,
) -> Result<String, ProjectError> {
    engine.read_transcript_file(&path)
}

#[tauri::command]
pub async fn import_transcript(
    engine: State<'_, Engine>,
    project_id: String,
    text: String,
) -> Result<Project, ProjectError> {
    engine.import_transcript(&project_id, &text)
}

#[tauri::command]
pub async fn remove_transcript(
    engine: State<'_, Engine>,
    project_id: String,
) -> Result<Project, ProjectError> {
    engine.remove_transcript(&project_id)
}

/// Answers when the analysis is over. It goes on if the interface is reloaded.
#[tauri::command]
pub async fn analyse_clip(
    engine: State<'_, Engine>,
    project_id: String,
    clip_id: String,
    on_progress: Channel<f64>,
) -> Result<(), GenerationError> {
    engine
        .analyse_clip(&project_id, &clip_id, |ratio| {
            // Only fails when the window is gone: nobody is left to be told.
            let _ = on_progress.send(ratio);
        })
        .await
}

#[tauri::command]
pub async fn cancel_analysis(engine: State<'_, Engine>, clip_id: String) -> Result<(), ()> {
    engine.cancel_analysis(&clip_id);
    Ok(())
}

#[tauri::command]
pub async fn framing_preview(
    engine: State<'_, Engine>,
    project_id: String,
    clip_id: String,
) -> Result<Option<FramingPreview>, ProjectError> {
    engine.framing_preview(&project_id, &clip_id)
}

/// Answers when all the clips are over. The batch goes on if the interface is reloaded.
#[tauri::command]
pub async fn generate_clips(
    engine: State<'_, Engine>,
    project_id: String,
    clip_ids: Vec<String>,
) -> Result<(), GenerationError> {
    engine.generate_clips(&project_id, &clip_ids).await
}

#[tauri::command]
pub async fn cancel_clip(engine: State<'_, Engine>, clip_id: String) -> Result<(), ()> {
    engine.cancel_clip(&clip_id);
    Ok(())
}

#[tauri::command]
pub async fn cancel_all_clips(engine: State<'_, Engine>) -> Result<(), ()> {
    engine.cancel_all_clips();
    Ok(())
}

#[tauri::command]
pub async fn project_measures(
    engine: State<'_, Engine>,
    project_id: String,
) -> Result<Measures, ProjectError> {
    engine.measures(&project_id)
}

/// The task that sends the jobs to the interface.
#[derive(Default)]
pub struct JobsFollower(Mutex<Option<JoinHandle<()>>>);

/// Sends all the jobs now, then at each change. The interface calls it again when it is
/// reloaded, which replaces the previous channel.
#[tauri::command]
pub async fn follow_jobs(
    engine: State<'_, Engine>,
    follower: State<'_, JobsFollower>,
    on_change: Channel<Vec<Job>>,
) -> Result<(), ()> {
    let mut jobs = engine.jobs();
    jobs.mark_changed();
    let task = tauri::async_runtime::spawn(async move {
        while jobs.changed().await.is_ok() {
            let current = jobs.borrow_and_update().clone();
            // Only fails when the window is gone: nobody is left to be told.
            let _ = on_change.send(current);
        }
    });
    if let Some(previous) = follower.0.lock().unwrap().replace(task) {
        previous.abort();
    }
    Ok(())
}

/// Lets the web view read the video of a project until the application is closed. No other
/// file can be read.
fn allow_playback(app: &AppHandle, video: &Path) {
    // On failure, the player explains that the video cannot be played.
    let _ = app.asset_protocol_scope().allow_file(video);
}

fn not_saved(error: std::io::Error) -> String {
    format!("L'emplacement choisi n'a pas pu être enregistré : {error}")
}
