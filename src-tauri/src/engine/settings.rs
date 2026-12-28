use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::storage;

const FILE_NAME: &str = "settings.json";

/// What the application remembers between two launches, outside any project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Locations chosen by the user. `None` means that nothing was chosen.
    pub ffmpeg_path: Option<PathBuf>,
    pub whisper_model_path: Option<PathBuf>,
    /// The project to restore at the next launch.
    pub last_project_id: Option<String>,
}

impl Settings {
    /// Missing or damaged settings must not prevent the application from starting: the
    /// diagnostic then shows that nothing is chosen, and the user can choose again.
    pub(super) fn load(data_dir: &Path) -> Self {
        fs::read(data_dir.join(FILE_NAME))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub(super) fn save(&self, data_dir: &Path) -> io::Result<()> {
        storage::write_json(&data_dir.join(FILE_NAME), self)
    }
}
