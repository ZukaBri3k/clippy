//! The engine holds every rule of the application and knows nothing about Tauri.
//! The Tauri commands and the automated tests both go through [`Engine`].

mod diagnostic;
mod media_tools;
mod settings;
mod whisper_model;

use std::io;
use std::path::PathBuf;
use std::sync::Mutex;

pub use diagnostic::{Capabilities, Check, Dependency, Diagnostic, Impact, Problem, Status};
pub use media_tools::SearchPaths;
pub use settings::Settings;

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

    fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut current = self.settings.lock().unwrap();
        let mut updated = current.clone();
        change(&mut updated);
        updated.save(&self.data_dir)?;
        *current = updated;
        Ok(())
    }
}
