//! The simple list from which a project is reopened.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use super::download;
use super::project::{self, ProjectError, ProjectFile};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ProjectList {
    /// The last one modified comes first.
    pub projects: Vec<ProjectSummary>,
    /// Why the other project files cannot be opened. They are left untouched.
    pub unreadable: Vec<ProjectError>,
}

/// What is needed to recognise a project.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub id: String,
    /// `None` when the project is named after its video.
    pub title: Option<String>,
    /// The video, which may have been moved since.
    pub source: PathBuf,
    /// Its duration, in seconds.
    pub duration: f64,
    /// The video was downloaded by the application: it is deleted with the project.
    pub downloaded: bool,
    pub clip_count: usize,
    /// In milliseconds since 1970.
    pub modified: u64,
}

pub(super) fn read(data_dir: &Path) -> Result<ProjectList, ProjectError> {
    let dir = project::dir(data_dir);
    let unreadable = |_| ProjectError::UnreadableProject { path: dir.clone() };
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        // It is created with the first project.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(ProjectList::default()),
        Err(error) => return Err(unreadable(error)),
    };

    let mut list = ProjectList::default();
    let mut projects = Vec::new();
    for entry in entries {
        let path = entry.map_err(unreadable)?.path();
        // Leaves out the temporary files, and those added by macOS.
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let modified = modification_time(&path);
        match ProjectFile::load_path(path) {
            Ok(Some(file)) => projects.push((modified, file.project)),
            // Deleted in the meantime.
            Ok(None) => {}
            Err(error) => list.unreadable.push(error),
        }
    }
    projects.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    list.projects = projects
        .into_iter()
        .map(|(modified, project)| ProjectSummary {
            id: project.id,
            title: project.title,
            downloaded: download::source_dir(data_dir, &project.source.path).is_some(),
            source: project.source.path,
            duration: project.source.duration,
            clip_count: project.clips.len(),
            modified: modified
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_millis() as u64),
        })
        .collect();
    Ok(list)
}

fn modification_time(path: &Path) -> SystemTime {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .unwrap_or(UNIX_EPOCH)
}
