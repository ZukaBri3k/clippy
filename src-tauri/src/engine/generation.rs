//! Turns the clips of a project into vertical videos.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use uuid::Uuid;

use super::batch::Job;
use super::clip::{Clip, ClipFieldError};
use super::diagnostic::{Dependency, Problem};
use super::export::{self, Export};
use super::faces::FaceDetector;
use super::framing::FramingMode;
use super::framing_analysis::{self, FramingAnalysis, SavedAnalyses, Subject};
use super::media_tools::{self, Tool, Tools};
use super::project::{Project, ProjectError};
use super::source::Source;
use super::subtitles::{self, SubtitleFiles, SubtitleStyle};
use super::transcription::{self, Transcriber, Word};

/// Format of every export.
pub(super) const WIDTH: u32 = 1080;
pub(super) const HEIGHT: u32 = 1920;
pub(super) const FRAME_RATE: u32 = 30;
pub(super) const SAMPLE_RATE: u32 = 48_000;

pub(super) const VIDEO_ENCODER: &str = "libx264";
pub(super) const AUDIO_ENCODER: &str = "aac";

/// Hidden, and in the destination so that it is on the same volume as the export.
/// The name ends with the identifier of the job.
const TEMPORARY_DIR_PREFIX: &str = ".clippy-";

/// How far the generation of a clip is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "camelCase")]
pub enum Progress {
    Preparation,
    /// The search for the faces and the cuts. Only for an automatic framing whose analysis is
    /// not known yet. `ratio` goes from 0 to 1.
    Analysis {
        ratio: f64,
    },
    /// Only for subtitles that do not come from a transcript. Its progress is unknown.
    Transcription,
    /// `ratio` goes from 0 to 1.
    Rendering {
        ratio: f64,
    },
    Verification,
}

/// Why a batch was refused, or why one of its clips could not be generated. No incomplete
/// file is left in the destination.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// The voice cannot be transcribed, and the transcript does not cover every clip. Or no
    /// subtitles can be drawn at all. Without them, the clips can be generated.
    SubtitlesUnavailable {
        dependency: Dependency,
        problem: Problem,
    },
    /// The source has no sound to transcribe, and the transcript does not cover every clip.
    SourceWithoutSound,
    /// The faces or the cuts of the clip could not be searched. `log` tells why.
    AnalysisFailed {
        log: String,
    },
    /// The speech could not be turned into text. `log` is what the tool reported.
    TranscriptionFailed {
        log: String,
    },
    /// FFmpeg stopped before the end. `log` is what it reported.
    RenderFailed {
        log: String,
    },
    /// The application was closed before the end.
    Interrupted,
    /// The file produced is not the expected one. `log` tells what was found.
    InvalidExport {
        log: String,
    },
}

/// A clip that cannot be launched, with everything to correct.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    pub ffmpeg: Tool,
    ffprobe: Tool,
    face_detector: Arc<dyn FaceDetector>,
    saved_analyses: SavedAnalyses,
    /// `None` when the voice cannot be transcribed, or does not have to be.
    pub transcriber: Option<Arc<dyn Transcriber>>,
}

impl Generator {
    /// Fails when something that no clip can do without is missing.
    pub(super) async fn new(
        tools: Tools,
        face_detector: Arc<dyn FaceDetector>,
        saved_analyses: SavedAnalyses,
    ) -> Result<Self, GenerationError> {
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
        Ok(Self {
            ffmpeg,
            ffprobe,
            face_detector,
            saved_analyses,
            transcriber: None,
        })
    }

    /// Generates the clip at this position of the list, from 0. Dropping the future stops
    /// the tools, then deletes the temporary files.
    pub(super) async fn run(
        &self,
        job: Uuid,
        project: &Project,
        position: usize,
        on_progress: impl Fn(Progress),
    ) -> Result<Export, GenerationError> {
        on_progress(Progress::Preparation);
        let clip = &project.clips[position];
        let source = &project.source;
        // Deleted with its content when this function ends, whatever the result.
        let (destination, temporary_dir) = prepare(project, job)?;
        let rendered = temporary_dir.path().join("export.mp4");

        let frames = frame_count(clip);
        let duration = f64::from(frames) / f64::from(FRAME_RATE);
        let framing_filter =
            if clip.framing.mode == FramingMode::Automatic && source.is_wider_than_zone() {
                let analysis = self
                    .analyse(source, clip, frames, temporary_dir.path(), &on_progress)
                    .await?;
                let positions = analysis.positions(clip.framing.position);
                moving_crop(source, &positions, temporary_dir.path())
                    .map_err(|error| not_writable(destination, &error))?
            } else {
                fixed_crop(clip.framing.position)
            };

        let with_subtitles = project.render_settings.subtitles.enabled;
        let mut subtitles = None;
        let mut approximate = false;
        if with_subtitles {
            let words = match (given_words(project, clip), &self.transcriber) {
                (Some(given), None) => {
                    approximate = given.approximate;
                    given.words
                }
                (Some(given), Some(_)) if !given.approximate => given.words,
                (_, Some(transcriber)) => {
                    on_progress(Progress::Transcription);
                    let dir = temporary_dir.path();
                    self.transcribe(&**transcriber, project, clip, duration, dir)
                        .await
                        .map_err(|log| GenerationError::TranscriptionFailed { log })?
                }
                // Refused at the launch.
                (None, None) => Vec::new(),
            };
            let style = project.render_settings.subtitles.style;
            subtitles = subtitles::write(temporary_dir.path(), &words, duration, style)
                .map_err(|error| not_writable(destination, &error))?;
        }

        on_progress(Progress::Rendering { ratio: 0.0 });
        let subtitles_filter = subtitles.as_ref().map(SubtitleFiles::filter);
        let arguments = render_arguments(
            source,
            framing_filter,
            clip.start,
            frames,
            duration,
            subtitles_filter,
        );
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
        let (path, renamed_from) = export::place(&rendered, destination, position + 1, &clip.title)
            .map_err(|error| not_writable(destination, &error))?;
        Ok(Export {
            path,
            renamed_from,
            without_speech: with_subtitles && subtitles.is_none(),
            approximate_subtitles: approximate && subtitles.is_some(),
        })
    }

    /// Returns the analysis saved for this clip, or makes it. `dir` receives temporary files.
    async fn analyse(
        &self,
        source: &Source,
        clip: &Clip,
        frames: u32,
        dir: &Path,
        on_progress: impl Fn(Progress),
    ) -> Result<FramingAnalysis, GenerationError> {
        // Read first: the source could be replaced during the analysis.
        let subject = Subject::new(source, clip);
        if let Some(saved) = self.saved_analyses.find(&clip.id, &subject) {
            return Ok(saved);
        }
        on_progress(Progress::Analysis { ratio: 0.0 });
        let detector = &self.face_detector;
        let on_ratio = |ratio| on_progress(Progress::Analysis { ratio });
        let analysis = framing_analysis::analyse(
            &self.ffmpeg.path,
            detector,
            source,
            clip.start,
            frames,
            dir,
            on_ratio,
        )
        .await;
        // An unreadable source explains more than the report of FFmpeg.
        check_source(source)?;
        let analysis = analysis.map_err(|log| GenerationError::AnalysisFailed { log })?;
        self.saved_analyses.save(&clip.id, subject, &analysis);
        Ok(analysis)
    }

    /// `duration` is the one of the export, in seconds. The sound is written in `dir`.
    async fn transcribe(
        &self,
        transcriber: &dyn Transcriber,
        project: &Project,
        clip: &Clip,
        duration: f64,
        dir: &Path,
    ) -> Result<Vec<Word>, String> {
        let audio = dir.join("speech.wav");
        let source = &project.source.path;
        transcription::extract_audio(&self.ffmpeg.path, source, clip.start, duration, &audio)
            .await?;
        let language = project.render_settings.subtitles.language;
        let words = transcriber.transcribe(&audio, language).await?;
        Ok(subtitles::without_stretching(words))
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
            GenerationError::AnalysisFailed { log } => ("analyse du cadrage", log.clone()),
            GenerationError::TranscriptionFailed { log } => ("transcription", log.clone()),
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

/// What the transcript of the project says during a clip.
pub(super) struct GivenWords {
    words: Vec<Word>,
    /// Its times are too rough for subtitles: the transcription is better.
    approximate: bool,
}

/// Returns `None` when the project has no transcript, or when it does not cover the clip. The
/// same goes for a highlighted word: a transcript does not tell when each one is spoken.
pub(super) fn given_words(project: &Project, clip: &Clip) -> Option<GivenWords> {
    if project.render_settings.subtitles.style == SubtitleStyle::HighlightedWord {
        return None;
    }
    let transcript = project.transcript.as_ref()?;
    let words = transcript.words(clip.start, clip.end - clip.start);
    (!words.is_empty()).then_some(GivenWords {
        words,
        approximate: transcript.is_approximate(),
    })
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
    prepare(project, Uuid::new_v4()).map(drop)
}

fn temporary_dir_name(job: Uuid) -> String {
    format!("{TEMPORARY_DIR_PREFIX}{job}")
}

/// Deletes what a job has left in its destination when the application stopped abruptly.
/// The folders of the other jobs are not touched.
pub(super) fn delete_unfinished(job: &Job) {
    if let Some(destination) = &job.settings.destination {
        // Usually there is nothing to delete.
        let _ = fs::remove_dir_all(destination.join(temporary_dir_name(job.id)));
    }
}

/// Returns the destination, and a new folder in it that is deleted when it is dropped.
fn prepare(project: &Project, job: Uuid) -> Result<(&Path, TempDir), GenerationError> {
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
        .prefix(&temporary_dir_name(job))
        .rand_bytes(0)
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

/// Keeps the sound of the clip, in seconds from the position FFmpeg was sent to. The
/// transcription uses it too, so that the words have the times of the image.
pub(super) fn audio_filter(sample_rate: u32, duration: f64) -> String {
    // A sound that starts late or stops early is completed with silence.
    format!(
        "atrim=start=0:end={duration},aresample={sample_rate}:async=1:first_pts=0,\
         apad,atrim=end={duration}"
    )
}

/// Keeps the zone at this position, from 0 to 1, in the size of the exports.
fn fixed_crop(position: f64) -> Vec<String> {
    vec![
        // The largest 9:16 zone of the displayed image, whose pixels may not be square.
        // FFmpeg has already applied the rotation. It usually cuts at even positions
        // only: with an even width, the zone reaches the right edge of an even image.
        format!(
            "crop=w='min(iw,2*round(ih*{WIDTH}/{HEIGHT}/sar/2))'\
             :h='min(ih,iw*sar*{HEIGHT}/{WIDTH})':x='(iw-ow)*{position}'"
        ),
        format!("scale={WIDTH}:{HEIGHT}:out_range=tv"),
        "setsar=1".to_owned(),
        "format=yuv420p".to_owned(),
    ]
}

/// Same, with one position for each image of the export. They are written in `dir`. The image
/// must be wider than the zone.
fn moving_crop(source: &Source, positions: &[f64], dir: &Path) -> io::Result<Vec<String>> {
    // The image is enlarged first: the zone then moves by one pixel of the export at least,
    // instead of one pixel of the source, which would be seen as a tremor.
    let ratio = f64::from(source.width) / f64::from(source.height);
    let width = 2 * (f64::from(HEIGHT) * ratio / 2.0).round() as u32;
    let travel = f64::from(width - WIDTH);
    let mut current = None;
    let mut commands = String::new();
    for (index, position) in positions.iter().enumerate() {
        let left = (travel * position).round() as u32;
        if current != Some(left) {
            // Half an image early, whatever the rounding of the times is.
            let time = ((index as f64 - 0.5) / f64::from(FRAME_RATE)).max(0.0);
            commands.push_str(&format!("{time:.4} crop x {left};\n"));
            current = Some(left);
        }
    }
    let path = dir.join("framing.txt");
    fs::write(&path, commands)?;
    Ok(vec![
        format!("scale={width}:{HEIGHT}:out_range=tv"),
        "setsar=1".to_owned(),
        "format=yuv420p".to_owned(),
        format!("sendcmd=f={}", media_tools::filter_value(&path)),
        // Not only at even positions.
        format!("crop={WIDTH}:{HEIGHT}:0:0:exact=1"),
    ])
}

/// Everything FFmpeg needs except the output file. The arguments never go through a shell.
/// `duration` is the one of these `frames`, in seconds.
fn render_arguments(
    source: &Source,
    framing_filter: Vec<String>,
    start: f64,
    frames: u32,
    duration: f64,
    subtitles_filter: Option<String>,
) -> Vec<String> {
    // Reading starts at the key image before the clip, with negative times. `fps` then
    // begins with the image displayed at `start`, even if it appeared long before, as in
    // the recording of a still screen. For the same reason the last image is held.
    let mut video_filter = vec![
        format!("fps={FRAME_RATE}:start_time=0"),
        "tpad=stop_mode=clone:stop=-1".to_owned(),
    ];
    video_filter.extend(framing_filter);
    video_filter.extend(subtitles_filter);
    let video_filter = video_filter.join(",");
    let audio_filter = audio_filter(SAMPLE_RATE, duration);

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
