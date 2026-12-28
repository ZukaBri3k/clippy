use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "settings.json";

/// Locations chosen by the user. `None` means that nothing was chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub ffmpeg_path: Option<PathBuf>,
    pub whisper_model_path: Option<PathBuf>,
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

    /// Replaces the file in one step, so that an interruption never leaves half of it.
    pub(super) fn save(&self, data_dir: &Path) -> io::Result<()> {
        fs::create_dir_all(data_dir)?;
        let temporary = data_dir.join(format!("{FILE_NAME}.tmp"));
        let mut file = File::create(&temporary)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.sync_all()?;
        fs::rename(temporary, data_dir.join(FILE_NAME))
    }
}
