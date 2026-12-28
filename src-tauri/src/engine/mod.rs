//! The engine holds every rule of the application and knows nothing about Tauri.
//! The Tauri commands and the automated tests both go through [`Engine`].

mod diagnostic;
mod media_tools;
mod project;
mod settings;
mod source;
mod storage;
mod whisper_model;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub use diagnostic::{Capabilities, Check, Dependency, Diagnostic, Impact, Problem, Status};
pub use media_tools::SearchPaths;
pub use project::{Project, ProjectError};
pub use settings::Settings;
pub use source::Source;

pub struct Engine {
    data_dir: PathBuf,
    search: SearchPaths,
    settings: Mutex<Settings>,
}

impl Engine {
    /// Opens the engine on its data directory, which is created on the first write.
    pub fn open(data_dir: impl Into<PathBuf>, search: SearchPaths) -> Self {
        let data_dir = data_dir.into();
        Self {
            settings: Mutex::new(Settings::load(&data_dir)),
            data_dir,
            search,
        }
    }

    /// Checks everything the application depends on, as it is right now.
    pub async fn diagnose(&self) -> Diagnostic {
        let settings = self.settings.lock().unwrap().clone();
        diagnostic::run(&self.search, settings).await
    }

    /// Chooses the FFmpeg to try first. `None` goes back to the default search.
    pub fn set_ffmpeg_path(&self, path: Option<PathBuf>) -> io::Result<()> {
        self.update_settings(|settings| settings.ffmpeg_path = path)
    }

    /// Chooses the Whisper model. `None` forgets it.
    pub fn set_whisper_model_path(&self, path: Option<PathBuf>) -> io::Result<()> {
        self.update_settings(|settings| settings.whisper_model_path = path)
    }

    /// Creates a project from a local video, saves it and makes it the one to restore.
    pub async fn create_project(&self, video: &Path) -> Result<Project, ProjectError> {
        let ffmpeg_path = self.settings.lock().unwrap().ffmpeg_path.clone();
        let ffmpeg = media_tools::find_ffmpeg(&self.search, ffmpeg_path.as_deref()).await;
        let ffmpeg = ffmpeg.as_ref().map(|tool| tool.path.as_path());
        let ffprobe = media_tools::find_ffprobe(&self.search, ffmpeg)
            .await
            .ok_or(ProjectError::FfprobeNotFound)?;

        let video = std::path::absolute(video).map_err(|_| ProjectError::FileNotFound)?;
        let project = Project::new(source::analyse(&ffprobe.path, &video).await?);
        self.save_new_project(&project)
            .map_err(|error| ProjectError::NotSaved {
                reason: error.to_string(),
            })?;
        Ok(project)
    }

    fn save_new_project(&self, project: &Project) -> io::Result<()> {
        project.save(&self.data_dir)?;
        self.update_settings(|settings| settings.last_project_id = Some(project.id.clone()))
            .inspect_err(|_| {
                // Nothing refers to this project: it must not be left behind.
                let _ = project.delete(&self.data_dir);
            })
    }

    /// Returns the last opened project, or `None` when there is none to restore.
    pub fn last_project(&self) -> Result<Option<Project>, ProjectError> {
        let id = self.settings.lock().unwrap().last_project_id.clone();
        match id {
            Some(id) => Project::load(&self.data_dir, &id),
            None => Ok(None),
        }
    }

    fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut current = self.settings.lock().unwrap();
        let mut updated = current.clone();
        change(&mut updated);
        updated.save(&self.data_dir)?;
        *current = updated;
        Ok(())
    }
}
