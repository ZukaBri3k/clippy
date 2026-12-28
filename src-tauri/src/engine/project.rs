use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::source::Source;
use super::storage;

/// Version of the project files written by this application.
const FORMAT_VERSION: u32 = 1;
const LAST_PROJECT_FILE_NAME: &str = "last-project.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub source: Source,
}

/// Why a project could not be created or restored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProjectError {
    /// FFprobe, which reads the videos, is not installed.
    FfprobeNotFound,
    /// The video does not exist.
    FileNotFound,
    /// The file cannot be read, or is not a video.
    UnreadableVideo,
    /// The end of the video is missing, for instance after an interrupted download.
    IncompleteVideo,
    /// The file only contains sound.
    NoVideoTrack,
    /// The project could not be written to the data directory.
    NotSaved { reason: String },
    /// The project file is damaged or cannot be read.
    UnreadableProject { path: PathBuf },
    /// The project file was written by a later version of the application.
    NewerProject { path: PathBuf },
}

#[derive(Serialize, Deserialize)]
struct ProjectFile<P> {
    version: u32,
    project: P,
}

#[derive(Deserialize)]
struct FileVersion {
    version: u32,
}

impl Project {
    pub(super) fn new(source: Source) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            source,
        }
    }

    pub(super) fn save(&self, data_dir: &Path) -> io::Result<()> {
        let file = ProjectFile {
            version: FORMAT_VERSION,
            project: self,
        };
        storage::write_json(&file_path(data_dir, &self.id), &file)
    }

    /// Returns `None` when the project file does not exist any more.
    pub(super) fn load(data_dir: &Path, id: &str) -> Result<Option<Self>, ProjectError> {
        let path = file_path(data_dir, id);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(ProjectError::UnreadableProject { path }),
        };
        // The version is read on its own first: it tells how to read the rest.
        match serde_json::from_slice(&bytes) {
            Ok(FileVersion { version }) if version > FORMAT_VERSION => {
                Err(ProjectError::NewerProject { path })
            }
            _ => serde_json::from_slice(&bytes)
                .map(|file: ProjectFile<Self>| Some(file.project))
                .map_err(|_| ProjectError::UnreadableProject { path }),
        }
    }

    pub(super) fn delete(&self, data_dir: &Path) -> io::Result<()> {
        fs::remove_file(file_path(data_dir, &self.id))
    }
}

/// Notes which project to restore at the next launch.
#[derive(Serialize, Deserialize)]
pub(super) struct LastProject {
    pub id: String,
}

impl LastProject {
    /// A missing or damaged note must not prevent the application from starting.
    pub(super) fn load(data_dir: &Path) -> Option<Self> {
        let bytes = fs::read(data_dir.join(LAST_PROJECT_FILE_NAME)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub(super) fn save(&self, data_dir: &Path) -> io::Result<()> {
        storage::write_json(&data_dir.join(LAST_PROJECT_FILE_NAME), self)
    }
}

fn file_path(data_dir: &Path, id: &str) -> PathBuf {
    data_dir.join("projects").join(format!("{id}.json"))
}
