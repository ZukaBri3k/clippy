//! Turns the clips of a project into vertical videos.

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tempfile::TempDir;

use super::clip::{Clip, ClipFieldError};
use super::export::{self, Export};
use super::media_tools::{self, Tool, Tools};
use super::project::{Project, ProjectError};
use super::source::Source;

/// Format of every export.
pub(super) const WIDTH: u32 = 1080;
pub(super) const HEIGHT: u32 = 1920;
pub(super) const FRAME_RATE: u32 = 30;
pub(super) const SAMPLE_RATE: u32 = 48_000;

pub(super) const VIDEO_ENCODER: &str = "libx264";
pub(super) const AUDIO_ENCODER: &str = "aac";

/// Hidden, and in the destination so that it is on the same volume as the export.
const TEMPORARY_DIR_PREFIX: &str = ".clippy-";

/// How far the generation of a clip is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "step", rename_all = "camelCase")]
pub enum Progress {
    Preparation,
    /// `ratio` goes from 0 to 1.
    Rendering {
        ratio: f64,
    },
    Verification,
}

/// Why a batch was refused, or why one of its clips could not be generated. No incomplete
/// file is left in the destination.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GenerationError {
    /// The project or the clip cannot be read.
    Project {
        error: ProjectError,
    },
    /// No clip was selected.
    NothingToGenerate,
    /// One of the clips is already waiting or being generated.
    AlreadyLaunched,
    /// At least one definition breaks a rule, for instance because the source is shorter
    /// than before.
    InvalidClips {
        clips: Vec<RefusedClip>,
    },
    /// FFmpeg or FFprobe is missing, its version is not supported, or FFmpeg does not
    /// include the encoders of the exports.
    FfmpegUnavailable,
    /// The source was moved or deleted.
    SourceNotFound {
        path: PathBuf,
    },
    DestinationNotChosen,
    /// The folder was moved or deleted, or its disk is not connected.
    DestinationNotFound {
        path: PathBuf,
    },
    DestinationNotWritable {
        path: PathBuf,
        reason: String,
    },
    /// FFmpeg stopped before the end. `log` is what it reported.
    RenderFailed {
        log: String,
    },
    /// The file produced is not the expected one. `log` tells what was found.
    InvalidExport {
        log: String,
    },
}

/// A clip that cannot be launched, with everything to correct.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RefusedClip {
    /// In the list, from 1: several clips can have the same title.
    pub position: usize,
    pub title: String,
    pub errors: Vec<ClipFieldError>,
}

impl From<ProjectError> for GenerationError {
    fn from(error: ProjectError) -> Self {
        Self::Project { error }
    }
}

/// The tools that generate the clips, whose capabilities were checked.
pub(super) struct Generator {
    ffmpeg: Tool,
    ffprobe: Tool,
}

impl Generator {
    /// Fails when something that no clip can do without is missing.
    pub(super) async fn new(tools: Tools) -> Result<Self, GenerationError> {
        let Tools {
            ffmpeg: Some(ffmpeg),
            ffprobe: Some(ffprobe),
        } = tools
        else {
            return Err(GenerationError::FfmpegUnavailable);
        };
        let encoders = media_tools::list_names(&ffmpeg.path, "-encoders").await;
        let encodes = |name| encoders.iter().flatten().any(|encoder| encoder == name);
        if !ffmpeg.supported
            || !ffprobe.supported
            || !encodes(VIDEO_ENCODER)
            || !encodes(AUDIO_ENCODER)
        {
            return Err(GenerationError::FfmpegUnavailable);
        }
        Ok(Self { ffmpeg, ffprobe })
    }

    /// Generates the clip at this position of the list, from 0.
    pub(super) async fn run(
        &self,
        project: &Project,
        position: usize,
        on_progress: impl Fn(Progress),
    ) -> Result<Export, GenerationError> {
        on_progress(Progress::Preparation);
        let clip = &project.clips[position];
        let source = &project.source;
        // Deleted with its content when this function ends, whatever the result.
        let (destination, temporary_dir) = prepare(project)?;
        let rendered = temporary_dir.path().join("export.mp4");

        let frames = frame_count(clip);
        let duration = f64::from(frames) / f64::from(FRAME_RATE);
        on_progress(Progress::Rendering { ratio: 0.0 });
        let framing = project.render_settings.framing;
        let arguments = render_arguments(source, framing, clip.start, frames, duration);
        media_tools::render(&self.ffmpeg.path, &arguments, &rendered, |seconds| {
            let ratio = (seconds / duration).clamp(0.0, 1.0);
            on_progress(Progress::Rendering { ratio });
        })
        .await
        .map_err(|log| GenerationError::RenderFailed { log })?;
        // FFmpeg completes the clip with a still image when the disk of the source is removed.
        check_source(source)?;

        on_progress(Progress::Verification);
        export::verify(&self.ffprobe.path, &rendered, duration)
            .await
            .map_err(|log| GenerationError::InvalidExport { log })?;
        export::place(&rendered, destination, position + 1, &clip.title)
            .map_err(|error| not_writable(destination, &error))
    }

    /// Writes the technical log of a failure.
    pub(super) fn describe(
        &self,
        project: &Project,
        position: usize,
        error: &GenerationError,
    ) -> String {
        let clip = &project.clips[position];
        let tool = |tool: &Tool| format!("{} ({})", tool.path.display(), tool.version);
        let destination = project.render_settings.destination.as_deref();
        let (step, detail) = match error {
            GenerationError::RenderFailed { log } => ("rendu", log.clone()),
            GenerationError::InvalidExport { log } => ("vérification", log.clone()),
            GenerationError::DestinationNotWritable { reason, .. } => {
                ("écriture dans la destination", reason.clone())
            }
            other => ("contrôle des fichiers", format!("{other:?}")),
        };
        format!(
            "Clip {} : {}\nDe {} s à {} s\nSource : {}\nDestination : {}\nFFmpeg : {}\n\
             FFprobe : {}\nÉtape : {step}\n\n{detail}",
            position + 1,
            clip.title,
            clip.start,
            clip.end,
            project.source.path.display(),
            destination.unwrap_or(Path::new("aucune")).display(),
            tool(&self.ffmpeg),
            tool(&self.ffprobe),
        )
    }
}

/// Checks everything a launch can check in advance about these clips and their files.
pub(super) fn check(project: &Project, positions: &[usize]) -> Result<(), GenerationError> {
    let clips: Vec<RefusedClip> = positions
        .iter()
        .filter_map(|&position| {
            let clip = &project.clips[position];
            let errors = clip.check(project.source.duration).err()?;
            Some(RefusedClip {
                position: position + 1,
                title: clip.title.clone(),
                errors,
            })
        })
        .collect();
    if !clips.is_empty() {
        return Err(GenerationError::InvalidClips { clips });
    }
    prepare(project).map(drop)
}

/// Returns the destination, and a new folder in it that is deleted when it is dropped.
fn prepare(project: &Project) -> Result<(&Path, TempDir), GenerationError> {
    check_source(&project.source)?;
    let destination = project
        .render_settings
        .destination
        .as_deref()
        .ok_or(GenerationError::DestinationNotChosen)?;
    if !destination.is_dir() {
        return Err(GenerationError::DestinationNotFound {
            path: destination.to_owned(),
        });
    }
    let temporary_dir = tempfile::Builder::new()
        .prefix(TEMPORARY_DIR_PREFIX)
        .tempdir_in(destination)
        .map_err(|error| not_writable(destination, &error))?;
    Ok((destination, temporary_dir))
}

fn check_source(source: &Source) -> Result<(), GenerationError> {
    if source.is_found() {
        return Ok(());
    }
    Err(GenerationError::SourceNotFound {
        path: source.path.clone(),
    })
}

fn not_writable(destination: &Path, error: &io::Error) -> GenerationError {
    GenerationError::DestinationNotWritable {
        path: destination.to_owned(),
        reason: error.to_string(),
    }
}

/// The number of images closest to the requested duration.
fn frame_count(clip: &Clip) -> u32 {
    let frames = (clip.end - clip.start) * f64::from(FRAME_RATE);
    (frames.round() as u32).max(1)
}

/// Everything FFmpeg needs except the output file. The arguments never go through a shell.
/// `duration` is the one of these `frames`, in seconds.
fn render_arguments(
    source: &Source,
    framing: f64,
    start: f64,
    frames: u32,
    duration: f64,
) -> Vec<String> {
    // Reading starts at the key image before the clip, with negative times. `fps` then
    // begins with the image displayed at `start`, even if it appeared long before, as in
    // the recording of a still screen. For the same reason the last image is held.
    let video_filter = [
        format!("fps={FRAME_RATE}:start_time=0"),
        "tpad=stop_mode=clone:stop=-1".to_owned(),
        // The largest 9:16 zone of the displayed image, whose pixels may not be square.
        // FFmpeg has already applied the rotation. It usually cuts at even positions
        // only: with an even width, the zone reaches the right edge of an even image.
        format!(
            "crop=w='min(iw,2*round(ih*{WIDTH}/{HEIGHT}/sar/2))'\
             :h='min(ih,iw*sar*{HEIGHT}/{WIDTH})':x='(iw-ow)*{framing}'"
        ),
        format!("scale={WIDTH}:{HEIGHT}:out_range=tv"),
        "setsar=1".to_owned(),
        "format=yuv420p".to_owned(),
    ]
    .join(",");
    // A sound that starts late or stops early is completed with silence.
    let audio_filter = format!(
        "atrim=start=0:end={duration},aresample={SAMPLE_RATE}:async=1:first_pts=0,\
         apad,atrim=end={duration}"
    );

    let mut arguments: Vec<String> = ["-noaccurate_seek", "-ss"].map(str::to_owned).into();
    arguments.push(start.to_string());
    arguments.push("-i".to_owned());
    // The path was read from a JSON project file: it is valid Unicode.
    arguments.push(source.path.to_string_lossy().into_owned());
    if !source.has_audio {
        let silence = format!("anullsrc=r={SAMPLE_RATE}:cl=stereo");
        arguments.extend(["-f", "lavfi", "-i", &silence].map(str::to_owned));
    }
    let frames = frames.to_string();
    let sample_rate = SAMPLE_RATE.to_string();
    arguments.extend(
        [
            // `V` leaves out the cover images.
            "-map",
            "0:V:0",
            "-map",
            if source.has_audio { "0:a:0" } else { "1:a:0" },
            "-vf",
            &video_filter,
            "-frames:v",
            &frames,
            "-af",
            &audio_filter,
            "-c:v",
            VIDEO_ENCODER,
            "-crf",
            "20",
            "-c:a",
            AUDIO_ENCODER,
            "-b:a",
            "192k",
            "-ar",
            &sample_rate,
            "-ac",
            "2",
            // The source may hold a location or chapters, which must not be published.
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-movflags",
            "+faststart",
        ]
        .map(str::to_owned),
    );
    arguments
}
