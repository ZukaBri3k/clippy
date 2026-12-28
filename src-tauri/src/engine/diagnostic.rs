use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::generation;
use super::media_tools::{self, SearchPaths, Tool, Tools};
use super::settings::Settings;
use super::whisper_model::{self, WhisperModel};
use super::youtube;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Dependency {
    Ffmpeg,
    Ffprobe,
    Libx264,
    Aac,
    AssFilter,
    WhisperCli,
    WhisperModel,
    YtDlp,
}

/// What the user loses when a dependency is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Impact {
    /// No clip can be generated.
    GenerationBlocked,
    /// Clips can only be exported without subtitles.
    SubtitlesUnavailable,
    /// Subtitles are only possible from a transcript provided by the user.
    TranscriptRequired,
    /// YouTube videos cannot be downloaded. Everything else works.
    YoutubeUnavailable,
}

impl Dependency {
    fn impact(self) -> Impact {
        match self {
            Self::Ffmpeg | Self::Ffprobe | Self::Libx264 | Self::Aac => Impact::GenerationBlocked,
            Self::AssFilter => Impact::SubtitlesUnavailable,
            Self::WhisperCli | Self::WhisperModel => Impact::TranscriptRequired,
            Self::YtDlp => Impact::YoutubeUnavailable,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Problem {
    /// No working executable was found.
    NotFound,
    /// No working yt-dlp was found.
    YtDlpNotFound,
    /// No working whisper.cpp was found.
    WhisperCliNotFound,
    /// The capability could not be checked without FFmpeg.
    FfmpegNotFound,
    /// The FFmpeg in use was built without this capability.
    NotIncluded,
    /// The FFmpeg in use did not answer when asked for its capabilities.
    QueryFailed,
    /// This FFmpeg is older than version 8, or its version could not be read.
    UnsupportedVersion { path: PathBuf, version: String },
    /// The user has not chosen a file, and there is no default one.
    NotChosen,
    /// The chosen file does not exist any more.
    FileNotFound,
    /// The chosen file exists but cannot be read.
    FileUnreadable,
    /// The chosen file is not a whisper.cpp model.
    NotAWhisperModel,
    /// The chosen model is cut short, for instance by an interrupted download.
    IncompleteModel,
    /// The chosen model only understands English.
    EnglishOnlyModel,
    /// The chosen model does not tell when each word is spoken: none can be highlighted.
    NoWordTimes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Available {
        path: Option<PathBuf>,
        version: Option<String>,
    },
    Unavailable {
        problem: Problem,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub dependency: Dependency,
    pub impact: Impact,
    pub status: Status,
}

/// What the user can do with the dependencies as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Capabilities {
    pub generation: bool,
    pub subtitles: bool,
    pub transcription: bool,
    /// Highlighting the word being spoken.
    pub highlighting: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub checks: Vec<Check>,
    pub capabilities: Capabilities,
    /// The locations chosen by the user, whether they work or not.
    pub settings: Settings,
    /// The FFmpeg chosen by the user does not run, so the default search was used.
    pub chosen_ffmpeg_ignored: bool,
}

pub(super) async fn run(search: &SearchPaths, settings: Settings) -> Diagnostic {
    let Tools { ffmpeg, ffprobe } =
        media_tools::find_tools(search, settings.ffmpeg_path.as_deref()).await;
    let ffmpeg_path = ffmpeg.as_ref().map(|tool| tool.path.clone());

    let (encoders, filters) = match &ffmpeg_path {
        Some(path) => (
            media_tools::list_names(path, "-encoders")
                .await
                .ok_or(Problem::QueryFailed),
            media_tools::list_names(path, "-filters")
                .await
                .ok_or(Problem::QueryFailed),
        ),
        None => (Err(Problem::FfmpegNotFound), Err(Problem::FfmpegNotFound)),
    };

    let model = chosen_model(search, &settings);
    let words_are_timed = model.as_ref().is_ok_and(WhisperModel::times_words);
    let model = match model {
        Ok(model) => Status::Available {
            path: Some(model.path),
            version: None,
        },
        Err(problem) => unavailable(problem),
    };

    let ass_filter = included(&filters, "ass");
    let subtitles_unavailable = matches!(ass_filter, Status::Unavailable { .. });

    let checks: Vec<Check> = [
        (Dependency::Ffmpeg, ffmpeg_status(ffmpeg)),
        (Dependency::Ffprobe, tool_status(ffprobe)),
        (
            Dependency::Libx264,
            included(&encoders, generation::VIDEO_ENCODER),
        ),
        (
            Dependency::Aac,
            included(&encoders, generation::AUDIO_ENCODER),
        ),
        (Dependency::AssFilter, ass_filter),
        (
            Dependency::WhisperCli,
            match find_whisper_cli(search).await {
                None => unavailable(Problem::WhisperCliNotFound),
                tool => tool_status(tool),
            },
        ),
        (Dependency::WhisperModel, model),
        (
            Dependency::YtDlp,
            match youtube::find_yt_dlp(search).await {
                None => unavailable(Problem::YtDlpNotFound),
                tool => tool_status(tool),
            },
        ),
    ]
    .into_iter()
    .map(|(dependency, status)| Check {
        dependency,
        impact: match dependency.impact() {
            // A transcript is no way around a missing `ass` filter.
            Impact::TranscriptRequired if subtitles_unavailable => Impact::SubtitlesUnavailable,
            impact => impact,
        },
        status,
    })
    .collect();

    Diagnostic {
        capabilities: Capabilities::new(&checks, words_are_timed),
        checks,
        chosen_ffmpeg_ignored: settings.ffmpeg_path.is_some()
            && settings.ffmpeg_path != ffmpeg_path,
        settings,
    }
}

/// Returns the Whisper model to use: the one of the user, or else the default one.
pub(super) fn chosen_model(
    search: &SearchPaths,
    settings: &Settings,
) -> Result<WhisperModel, Problem> {
    let default_model = search
        .default_whisper_model
        .as_ref()
        .filter(|path| path.exists());
    let path = settings.whisper_model_path.as_ref().or(default_model);
    let path = path.ok_or(Problem::NotChosen)?;
    whisper_model::check(path)
}

/// Returns the program of whisper.cpp, which `ffmpeg-full` installs with it.
pub(super) async fn find_whisper_cli(search: &SearchPaths) -> Option<Tool> {
    media_tools::find_program("whisper-cli", search).await
}

/// Fails when this FFmpeg cannot draw subtitles.
pub(super) async fn require_ass_filter(ffmpeg: &Path) -> Result<(), Problem> {
    let filters = media_tools::list_names(ffmpeg, "-filters")
        .await
        .ok_or(Problem::QueryFailed);
    match included(&filters, "ass") {
        Status::Unavailable { problem } => Err(problem),
        Status::Available { .. } => Ok(()),
    }
}

impl Capabilities {
    fn new(checks: &[Check], words_are_timed: bool) -> Self {
        let lost = |impact| {
            checks.iter().any(|check| {
                check.impact == impact && matches!(check.status, Status::Unavailable { .. })
            })
        };
        let generation = !lost(Impact::GenerationBlocked);
        let subtitles = generation && !lost(Impact::SubtitlesUnavailable);
        let transcription = subtitles && !lost(Impact::TranscriptRequired);
        Self {
            generation,
            subtitles,
            transcription,
            highlighting: transcription && words_are_timed,
        }
    }
}

fn unavailable(problem: Problem) -> Status {
    Status::Unavailable { problem }
}

fn ffmpeg_status(tool: Option<Tool>) -> Status {
    match tool {
        Some(Tool {
            path,
            version,
            supported: false,
        }) => unavailable(Problem::UnsupportedVersion { path, version }),
        tool => tool_status(tool),
    }
}

fn tool_status(tool: Option<Tool>) -> Status {
    match tool {
        Some(tool) => Status::Available {
            path: Some(tool.path),
            version: Some(tool.version),
        },
        None => unavailable(Problem::NotFound),
    }
}

fn included(names: &Result<Vec<String>, Problem>, name: &str) -> Status {
    match names {
        Err(problem) => unavailable(problem.clone()),
        Ok(names) if names.iter().any(|candidate| candidate == name) => Status::Available {
            path: None,
            version: None,
        },
        Ok(_) => unavailable(Problem::NotIncluded),
    }
}
