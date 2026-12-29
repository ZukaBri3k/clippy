//! Turns the clips of a project into vertical videos.

use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use uuid::Uuid;

use super::batch::Job;
use super::clip::{Clip, ClipFieldError};
use super::clip_analysis::ClipAnalyser;
use super::diagnostic::{Dependency, Problem};
use super::export::{self, Export};
use super::fonts::Font;
use super::framing_analysis::Passage;
use super::intro::Intro;
use super::media_tools::{self, Tool, Tools};
use super::project::{Project, ProjectError};
use super::source::Source;
use super::split_screen::Half;
use super::subtitles::{self, Background, SubtitleStyle};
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
    /// The font chosen for the subtitles or for the intro is not there any more.
    FontNotFound,
    /// FFmpeg cannot draw the title of the intro.
    IntroUnavailable,
    /// The source has no sound to transcribe, and the transcript does not cover every clip.
    SourceWithoutSound,
    /// The faces or the cuts of the clip could not be searched. `log` tells why.
    AnalysisFailed {
        log: String,
    },
    /// The user stopped an analysis launched on its own, or the application is being closed.
    AnalysisCancelled,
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
    analyser: Arc<ClipAnalyser>,
    /// `None` when the voice cannot be transcribed, or does not have to be.
    pub transcriber: Option<Arc<dyn Transcriber>>,
    /// `None` when the clips have no subtitles.
    pub subtitle_font: Option<Font>,
    /// `None` when the clips have no intro.
    pub intro_font: Option<Font>,
}

impl Generator {
    /// Fails when something that no clip can do without is missing.
    pub(super) async fn new(
        tools: Tools,
        analyser: Arc<ClipAnalyser>,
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
            analyser,
            transcriber: None,
            subtitle_font: None,
            intro_font: None,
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
        let mut split_images = Vec::new();
        let mut framing_filter = if clip.framing.needs_analysis(source) {
            let dir = temporary_dir.path();
            let on_ratio = |ratio| on_progress(Progress::Analysis { ratio });
            let analysis = self
                .analyser
                .analyse(&self.ffmpeg.path, source, clip, dir, on_ratio)
                .await?;
            let plan = analysis.plan(clip, source.ratio());
            let passages = plan.passages(clip.framing.position);
            split_images = find_split_images(&passages);
            variable_framing(source, &passages, dir)
                .map_err(|error| not_writable(destination, &error))?
        } else {
            fixed_crop(clip.framing.position)
        };

        let settings = &project.render_settings;
        let mut intro = None;
        if let Some(font) = &self.intro_font {
            let dir = temporary_dir.path();
            let drawn = Intro::new(&settings.intro, font, source, &clip.title, frames, dir)
                .map_err(|error| not_writable(destination, &error))?;
            framing_filter = drawn.filter(&framing_filter);
            intro = Some(drawn);
        }

        let mut subtitles = None;
        let mut approximate = false;
        if let Some(font) = &self.subtitle_font {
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
            let background = Background {
                split: &split_images,
                intro: intro.as_ref(),
            };
            let dir = temporary_dir.path();
            subtitles = subtitles::write(
                dir,
                &words,
                duration,
                &settings.subtitles,
                font,
                &background,
            )
            .map_err(|error| not_writable(destination, &error))?;
        }

        on_progress(Progress::Rendering { ratio: 0.0 });
        let without_speech = self.subtitle_font.is_some() && subtitles.is_none();
        let approximate_subtitles = approximate && subtitles.is_some();
        let arguments = render_arguments(
            source,
            framing_filter,
            clip.start,
            frames,
            duration,
            subtitles,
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
            without_speech,
            approximate_subtitles,
        })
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
    check_clips(project, positions)?;
    prepare(project, Uuid::new_v4()).map(drop)
}

/// Checks the definitions of these clips.
pub(super) fn check_clips(project: &Project, positions: &[usize]) -> Result<(), GenerationError> {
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
    if clips.is_empty() {
        Ok(())
    } else {
        Err(GenerationError::InvalidClips { clips })
    }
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

pub(super) fn check_source(source: &Source) -> Result<(), GenerationError> {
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
pub(super) fn frame_count(clip: &Clip) -> u32 {
    let frames = (clip.end - clip.start) * f64::from(FRAME_RATE);
    (frames.round() as u32).max(1)
}

/// Keeps the sound of the clip, in seconds from the position FFmpeg was sent to. The
/// transcription and the analysis use it too, so that what they hear has the times of the
/// image.
pub(super) fn audio_filter(sample_rate: u32, duration: f64) -> String {
    // A sound that starts late or stops early is completed with silence.
    format!(
        "atrim=start=0:end={duration},aresample={sample_rate}:async=1:first_pts=0,\
         apad,atrim=end={duration}"
    )
}

/// Keeps the zone at this position, from 0 to 1, in the size of the exports.
pub(super) fn fixed_crop(position: f64) -> String {
    format!(
        "{},scale={WIDTH}:{HEIGHT}:out_range=tv,setsar=1,format=yuv420p",
        largest_zone(position)
    )
}

/// Keeps the zone at this position, from 0 to 1, in the size it has in the source.
pub(super) fn largest_zone(position: f64) -> String {
    // The largest 9:16 zone of the displayed image, whose pixels may not be square.
    // FFmpeg has already applied the rotation. It usually cuts at even positions
    // only: with an even width, the zone reaches the right edge of an even image.
    format!(
        "crop=w='min(iw,2*round(ih*{WIDTH}/{HEIGHT}/sar/2))'\
         :h='min(ih,iw*sar*{HEIGHT}/{WIDTH})':x='(iw-ow)*{position}'"
    )
}

/// The images of an export that show a split screen, and the height of the top half in pixels.
fn find_split_images(passages: &[Passage]) -> Vec<(Range<usize>, u32)> {
    let mut end = 0;
    let mut split = Vec::new();
    for passage in passages {
        let start = end;
        end += passage.images();
        if let Passage::Split([top, _]) = passage {
            split.push((start..end, half_height(top)));
        }
    }
    split
}

/// Draws the passages of an export, one after the other. The files they need are written in
/// `dir`. The image must be wider than the zone.
fn variable_framing(source: &Source, passages: &[Passage], dir: &Path) -> io::Result<String> {
    if let [Passage::Full(positions)] = passages {
        return moving_zone(source, positions, &dir.join("framing.txt"));
    }
    // Each passage has its own copy of the video, of which it only keeps its images.
    let copies: String = (0..passages.len()).map(|i| format!("[in{i}]")).collect();
    let results: String = (0..passages.len()).map(|i| format!("[out{i}]")).collect();
    let mut graph = format!("split={}{copies};", passages.len());
    let mut start = 0;
    for (index, passage) in passages.iter().enumerate() {
        let end = start + passage.images();
        let file = |name: &str| dir.join(format!("framing-{index}{name}.txt"));
        let drawing = match passage {
            Passage::Full(positions) => moving_zone(source, positions, &file(""))?,
            Passage::Split([top, bottom]) => {
                let top = moving_half(source, top, &file("-top"))?;
                let bottom = moving_half(source, bottom, &file("-bottom"))?;
                format!(
                    "split[in{index}a][in{index}b];[in{index}a]{top}[top{index}];\
                     [in{index}b]{bottom}[bottom{index}];[top{index}][bottom{index}]vstack"
                )
            }
        };
        graph += &format!(
            "[in{index}]trim=start_frame={start}:end_frame={end},setpts=PTS-STARTPTS,\
             {drawing}[out{index}];"
        );
        start = end;
    }
    // The times are counted again, so that they are exactly the ones of the images.
    graph += &format!(
        "{results}concat=n={},settb=1/{FRAME_RATE},setpts=N,fps={FRAME_RATE}",
        passages.len()
    );
    Ok(graph)
}

/// Shows the 9:16 zone at one position for each image, from 0 to 1.
fn moving_zone(source: &Source, positions: &[f64], commands: &Path) -> io::Result<String> {
    let corners = positions.iter().map(|position| (*position, 0.0));
    let width = even(f64::from(HEIGHT) * source.ratio());
    let travel = f64::from(width - WIDTH);
    let corners = corners.map(|(position, top)| (travel * position, top));
    moving_crop((width, HEIGHT), (WIDTH, HEIGHT), corners, commands)
}

/// The height of a half in the export, in pixels.
fn half_height(half: &Half) -> u32 {
    even(f64::from(HEIGHT) * half.share)
}

/// Shows the zone of a half of a split screen.
fn moving_half(source: &Source, half: &Half, commands: &Path) -> io::Result<String> {
    // Only the part of the image where the zone goes is enlarged: the whole one would be huge
    // around a small zone.
    let width = half.width(source.ratio());
    let across = useful_part(half.corners.iter().map(|(left, _)| *left), width);
    let down = useful_part(half.corners.iter().map(|(_, top)| *top), half.height);
    let shown = half_height(half);
    let height = f64::from(shown) / half.height;
    let part = (across.end - across.start, down.end - down.start);
    let size = (
        even(height * source.ratio() * part.0).max(WIDTH),
        even(height * part.1).max(shown),
    );
    let corners = half.corners.iter().map(|(left, top)| {
        (
            (left - across.start) / part.0 * f64::from(size.0),
            (top - down.start) / part.1 * f64::from(size.1),
        )
    });
    let drawing = moving_crop(size, (WIDTH, shown), corners, commands)?;
    if part == (1.0, 1.0) {
        return Ok(drawing);
    }
    Ok(format!(
        "crop=w='round(iw*{})':h='round(ih*{})':x='round(iw*{})':y='round(ih*{})':exact=1,{drawing}",
        part.0, part.1, across.start, down.start
    ))
}

/// The part of a side of the image where a zone of this size goes, in fractions of it. `starts`
/// is where the zone begins in each image.
fn useful_part(starts: impl Iterator<Item = f64> + Clone, size: f64) -> Range<f64> {
    // Limits that are often between two pixels of the source, to be exact.
    const PARTS: f64 = 40.0;
    let first = starts.clone().fold(1.0, f64::min);
    let last = starts.fold(0.0, f64::max) + size;
    let start = (first * PARTS).floor() / PARTS;
    let end = (last * PARTS).ceil() / PARTS;
    start.max(0.0)..end.min(1.0)
}

fn even(size: f64) -> u32 {
    2 * (size / 2.0).round() as u32
}

/// Enlarges the image to this size, then only shows a part of it, whose top left corner is
/// given in pixels for each image. The moves are written in the file `commands`.
fn moving_crop(
    enlarged: (u32, u32),
    shown: (u32, u32),
    corners: impl Iterator<Item = (f64, f64)>,
    commands: &Path,
) -> io::Result<String> {
    // The image is enlarged first: the zone then moves by one pixel of the export at least,
    // instead of one pixel of the source, which would be seen as a tremor.
    let (width, height) = enlarged;
    let last = (width - shown.0, height - shown.1);
    // The commands are meant for this filter only, and not for those of the other passages.
    let name = commands.file_stem().unwrap_or_default().to_string_lossy();
    let mut current = None;
    let mut list = String::new();
    for (index, (left, top)) in corners.enumerate() {
        let corner = (
            (left.round() as u32).min(last.0),
            (top.round() as u32).min(last.1),
        );
        if current != Some(corner) {
            // Half an image early, whatever the rounding of the times is.
            let time = ((index as f64 - 0.5) / f64::from(FRAME_RATE)).max(0.0);
            let (x, y) = corner;
            list += &format!("{time:.4} crop@{name} x {x}, crop@{name} y {y};\n");
            current = Some(corner);
        }
    }
    fs::write(commands, list)?;
    // With `exact`, the zone does not only stand at even positions.
    Ok(format!(
        "scale={width}:{height}:out_range=tv,setsar=1,format=yuv420p,sendcmd=f={},\
         crop@{name}={}:{}:0:0:exact=1",
        media_tools::filter_value(commands),
        shown.0,
        shown.1
    ))
}

/// Everything FFmpeg needs except the output file. The arguments never go through a shell.
/// `duration` is the one of these `frames`, in seconds.
fn render_arguments(
    source: &Source,
    framing_filter: String,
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
    video_filter.push(framing_filter);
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
