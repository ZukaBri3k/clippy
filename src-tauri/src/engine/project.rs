use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

use super::batch::Job;
use super::clip::{Clip, ClipDraft, ClipFieldError};
use super::exchange::{self, ImportError, ImportMode};
use super::framing::{self, Framing, FramingMode};
use super::framing_correction::{self, FramingCorrection};
use super::gaming::GamingSettings;
use super::intro::IntroSettings;
use super::measures::{BatchMeasure, ClipMeasure, Measures};
use super::source::Source;
use super::storage;
use super::subtitles::SubtitleSettings;
use super::transcript::{IgnoredLine, Transcript};

/// Version of the project files written by this application.
const FORMAT_VERSION: u32 = 1;
const LAST_PROJECT_FILE_NAME: &str = "last-project.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    /// Chosen by the user. Without it, the project is named after its video.
    #[serde(default)]
    pub title: Option<String>,
    pub source: Source,
    /// The YouTube link the video comes from, for information only.
    #[serde(default)]
    pub reference: Option<String>,
    /// The timed text given by the user, if any.
    #[serde(default)]
    pub transcript: Option<Transcript>,
    /// In the order of the list. Projects created by version 0.1.0 have none.
    #[serde(default)]
    pub clips: Vec<Clip>,
    /// Projects created before the generation of clips have none.
    #[serde(default)]
    pub render_settings: RenderSettings,
    /// Projects created before the generations were measured have none.
    #[serde(default)]
    pub(super) measures: Measures,
}

/// What prevents the clips of a project from being generated, as it is right now.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCheck {
    /// `false` when the video was moved or deleted, or when its disk is not connected.
    pub source_found: bool,
    /// The clips that break a rule since the source was replaced.
    pub invalid_clips: Vec<InvalidClip>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvalidClip {
    pub clip_id: String,
    pub errors: Vec<ClipFieldError>,
}

/// What applies to every clip generated from the project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RenderSettings {
    /// The folder that receives the exports. `None` until the user chooses it.
    pub destination: Option<PathBuf>,
    pub subtitles: SubtitleSettings,
    /// Projects created before the intro have none.
    pub intro: IntroSettings,
}

/// Why a project could not be created, restored or changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProjectError {
    /// FFprobe, which reads the videos, is not installed.
    FfprobeNotFound,
    /// FFmpeg, which assembles the YouTube videos, is not installed.
    FfmpegNotFound,
    /// The video does not exist.
    FileNotFound,
    /// The file cannot be read, or is not a video.
    UnreadableVideo,
    /// The end of the video is missing, for instance after an interrupted download.
    IncompleteVideo,
    /// The file only contains sound.
    NoVideoTrack,
    /// The address is not a complete HTTPS address.
    InvalidUrl,
    /// The address leads to YouTube, but not to one video: a channel or a playlist.
    NotAYoutubeVideo,
    /// yt-dlp, which downloads the YouTube videos, is not installed.
    YtDlpNotFound,
    /// yt-dlp could not download the video. `reason` is what it reported.
    YoutubeRefused { reason: String },
    /// The YouTube video is a live broadcast, which is not over.
    LiveVideo,
    /// The address leads to something else than a video, such as a web page.
    NotAVideoUrl,
    /// The server answered with an HTTP error.
    DownloadRefused { status: u16 },
    /// The server sends to another address, which is not an HTTPS one.
    UnprotectedRedirect,
    /// The user cancelled the import.
    ImportCancelled,
    /// The server could not be reached, or stopped before the end of the file.
    DownloadFailed { reason: String },
    /// The downloaded file is not a complete Whisper model.
    InvalidModel,
    /// The project, or its downloaded video, could not be written to the data directory.
    NotSaved { reason: String },
    /// The project file could not be deleted.
    NotDeleted { reason: String },
    /// At least one value of the clip breaks a rule.
    InvalidClip { errors: Vec<ClipFieldError> },
    /// The imported text is not JSON. The column counts characters, from 1.
    MalformedImport { line: usize, column: usize },
    /// At least one imported value breaks a rule. Nothing was imported.
    InvalidImport { errors: Vec<ImportError> },
    /// The file to import does not exist, cannot be read or is not a text.
    UnreadableClipsFile,
    /// The file to import as a transcript does not exist, cannot be read or is not a text.
    UnreadableTranscriptFile,
    /// The file to import as a font does not exist, or is not a font that can be used.
    UnreadableFont,
    /// The font holds several weights in one file, which cannot be chosen from here.
    VariableFont,
    /// Nothing was understood in the imported transcript. `ignored` holds its lines.
    NoTranscriptEntry { ignored: Vec<IgnoredLine> },
    /// The clips could not be written to the chosen file.
    NotExported { reason: String },
    /// The clip to change does not exist any more.
    ClipNotFound,
    /// The project to change does not exist any more.
    ProjectNotFound,
    /// The project file is damaged or cannot be read.
    UnreadableProject { path: PathBuf },
    /// The project file was written by a later version of the application.
    NewerProject { path: PathBuf },
}

/// Everything that is saved about a project.
#[derive(Serialize, Deserialize)]
pub(super) struct ProjectFile {
    version: u32,
    pub project: Project,
    /// The last job of each clip. The waiting ones are over only if this application is
    /// not generating them.
    #[serde(default, deserialize_with = "readable_jobs")]
    pub jobs: Vec<Job>,
}

/// Leaves out the jobs written by a later version: they must not make the project
/// unreadable.
fn readable_jobs<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Job>, D::Error> {
    let jobs = Vec::<serde_json::Value>::deserialize(deserializer)?;
    Ok(jobs
        .into_iter()
        .filter_map(|job| serde_json::from_value(job).ok())
        .collect())
}

#[derive(Deserialize)]
struct FileVersion {
    version: u32,
}

impl Project {
    pub(super) fn new(source: Source) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            title: None,
            source,
            reference: None,
            transcript: None,
            clips: Vec::new(),
            render_settings: RenderSettings::default(),
            measures: Measures::default(),
        }
    }

    pub(super) fn add_clip(&mut self, draft: ClipDraft) -> Result<(), ProjectError> {
        self.check(&draft)?;
        let id = uuid::Uuid::new_v4().to_string();
        let title = self.default_title(self.clips.len());
        let framing = Framing::new(&self.source);
        self.clips.push(draft.into_clip(id, title, framing));
        Ok(())
    }

    pub(super) fn update_clip(&mut self, id: &str, draft: ClipDraft) -> Result<(), ProjectError> {
        let index = self.clip_index(id)?;
        self.check(&draft)?;
        let title = self.default_title(index);
        let framing = self.clips[index].framing.clone();
        self.clips[index] = draft.into_clip(id.to_owned(), title, framing);
        Ok(())
    }

    /// Each clip keeps its corrections, its choices for a game, and the one of a split screen in
    /// manual.
    pub(super) fn set_framing(
        &mut self,
        clip_ids: &[String],
        framing: Framing,
    ) -> Result<(), ProjectError> {
        for id in clip_ids {
            let index = self.clip_index(id)?;
            let current = &mut self.clips[index].framing;
            let split_screen = match framing.mode {
                FramingMode::Manual => current.split_screen,
                FramingMode::Automatic => framing.split_screen,
            };
            *current = Framing {
                split_screen,
                corrections: std::mem::take(&mut current.corrections),
                gaming: std::mem::take(&mut current.gaming),
                ..framing.clone().within_image()
            };
        }
        Ok(())
    }

    /// Each clip keeps its position, and its choice of a split screen in manual.
    pub(super) fn set_framing_mode(
        &mut self,
        clip_ids: &[String],
        mode: FramingMode,
        split_screen: bool,
    ) -> Result<(), ProjectError> {
        for id in clip_ids {
            let index = self.clip_index(id)?;
            let framing = &mut self.clips[index].framing;
            framing.mode = mode;
            if mode == FramingMode::Automatic {
                framing.split_screen = split_screen;
            }
        }
        Ok(())
    }

    pub(super) fn set_gaming(
        &mut self,
        clip_ids: &[String],
        gaming: GamingSettings,
    ) -> Result<(), ProjectError> {
        let gaming = gaming.within_image();
        for id in clip_ids {
            let index = self.clip_index(id)?;
            self.clips[index].framing.gaming = gaming.clone();
        }
        Ok(())
    }

    pub(super) fn correct_framing(
        &mut self,
        clip_id: &str,
        correction: FramingCorrection,
    ) -> Result<(), ProjectError> {
        let index = self.clip_index(clip_id)?;
        framing_correction::add(&mut self.clips[index].framing.corrections, correction);
        Ok(())
    }

    pub(super) fn cancel_correction(
        &mut self,
        clip_id: &str,
        start: f64,
    ) -> Result<(), ProjectError> {
        let index = self.clip_index(clip_id)?;
        let corrections = &mut self.clips[index].framing.corrections;
        corrections.retain(|correction| correction.start != start);
        Ok(())
    }

    pub(super) fn delete_clip(&mut self, id: &str) -> Result<(), ProjectError> {
        self.clips.remove(self.clip_index(id)?);
        self.measures.forget(id);
        Ok(())
    }

    pub(super) fn record_measure(&mut self, clip: ClipMeasure, batch: Option<BatchMeasure>) {
        if batch.is_some() {
            self.measures.last_batch = batch;
        }
        self.measures.forget(&clip.clip_id);
        // The clip may have been removed during its generation.
        if self.clip_index(&clip.clip_id).is_ok() {
            self.measures.clips.push(clip);
        }
    }

    pub(super) fn import_clips(
        &mut self,
        json: &str,
        mode: ImportMode,
    ) -> Result<(), ProjectError> {
        let drafts = exchange::read(json, self.source.duration)?;
        if mode == ImportMode::Replace {
            self.clips.clear();
            self.measures.clips.clear();
        }
        let first = self.clips.len();
        let framing = Framing::new(&self.source);
        self.clips.extend(drafts.into_iter().map(|draft| {
            // Named below, once the titles of all the clips are known.
            let id = uuid::Uuid::new_v4().to_string();
            draft.into_clip(id, String::new(), framing.clone())
        }));
        for index in first..self.clips.len() {
            if self.clips[index].title.is_empty() {
                self.clips[index].title = self.default_title(index);
            }
        }
        Ok(())
    }

    pub(super) fn clip_index(&self, id: &str) -> Result<usize, ProjectError> {
        self.clips
            .iter()
            .position(|clip| clip.id == id)
            .ok_or(ProjectError::ClipNotFound)
    }

    /// Names a clip after its position, or after the next number that is free.
    fn default_title(&self, index: usize) -> String {
        (index + 1..)
            .map(|number| format!("Clip {number}"))
            .find(|title| {
                let mut others = self.clips.iter().enumerate();
                !others.any(|(other, clip)| other != index && clip.title == *title)
            })
            .expect("a list cannot use every number")
    }

    pub(super) fn check(&self, draft: &ClipDraft) -> Result<(), ProjectError> {
        draft
            .check(self.source.duration)
            .map_err(|errors| ProjectError::InvalidClip { errors })
    }

    pub(super) fn invalid_clips(&self) -> Vec<InvalidClip> {
        let errors = |clip: &Clip| clip.check(self.source.duration).err();
        self.clips
            .iter()
            .filter_map(|clip| {
                Some(InvalidClip {
                    errors: errors(clip)?,
                    clip_id: clip.id.clone(),
                })
            })
            .collect()
    }
}

impl ProjectFile {
    pub(super) fn new(project: Project) -> Self {
        Self {
            version: FORMAT_VERSION,
            project,
            jobs: Vec::new(),
        }
    }

    /// Updates these jobs, or adds them in place of the previous ones of the same clips.
    /// Forgets those of the clips that were deleted.
    pub(super) fn record(&mut self, jobs: &[Job]) {
        for job in jobs {
            if let Some(known) = self.jobs.iter_mut().find(|known| known.id == job.id) {
                known.clone_from(job);
            } else {
                self.jobs.retain(|old| old.clip.id != job.clip.id);
                self.jobs.push(job.clone());
            }
        }
        let clips = &self.project.clips;
        self.jobs
            .retain(|job| job.is_active() || clips.iter().any(|clip| clip.id == job.clip.id));
    }

    pub(super) fn save(&self, data_dir: &Path) -> io::Result<()> {
        storage::write_json(&file_path(data_dir, &self.project.id), self)
    }

    /// Returns `None` when the project file does not exist any more.
    pub(super) fn load(data_dir: &Path, id: &str) -> Result<Option<Self>, ProjectError> {
        Self::load_path(file_path(data_dir, id))
    }

    /// Same as [`ProjectFile::load`], from the path of the file.
    pub(super) fn load_path(path: PathBuf) -> Result<Option<Self>, ProjectError> {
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
                .and_then(|mut content| {
                    framing::migrate_project_framing(&mut content);
                    framing::migrate_split_mode(&mut content);
                    serde_json::from_value(content)
                })
                .map(Some)
                .map_err(|_| ProjectError::UnreadableProject { path }),
        }
    }

    pub(super) fn delete(&self, data_dir: &Path) -> io::Result<()> {
        fs::remove_file(file_path(data_dir, &self.project.id))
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

    /// Restores nothing at the next launch, if this project was the one to restore.
    pub(super) fn forget(data_dir: &Path, id: &str) {
        if Self::load(data_dir).is_some_and(|last| last.id == id) {
            // A note left behind leads to no project, which restores nothing either.
            let _ = fs::remove_file(data_dir.join(LAST_PROJECT_FILE_NAME));
        }
    }
}

fn file_path(data_dir: &Path, id: &str) -> PathBuf {
    dir(data_dir).join(format!("{id}.json"))
}

/// Holds one file per project.
pub(super) fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("projects")
}
