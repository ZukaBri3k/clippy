//! Decides what each image of a clip shows when its framing is not manual: the zone follows the
//! person who speaks, or the image is split between two people. It changes on the cuts of the
//! source. The corrections of the user come last.

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::mpsc;

use super::clip::Clip;
use super::faces::{BYTES_PER_PIXEL, Face, FaceDetector, Image};
use super::framing::ZONE_RATIO;
use super::framing_correction::{self, CorrectedView, FramingCorrection};
use super::gaming::Gaming;
use super::generation::{FRAME_RATE, audio_filter};
use super::media_tools;
use super::source::Source;
use super::split_screen::{self, Duo, Half, ShownPair};
use super::storage;
use super::webcam::{self, Edges, Rectangle};

/// To be increased when what is found in the images changes: the saved analyses are then made
/// again. The choices are not saved.
const VERSION: u32 = 6;

/// The faces are searched in smaller images, which is faster.
const ANALYSIS_HEIGHT: u32 = 720;

/// How different two images in a row are on a cut, from 0 to 100.
const CUT_THRESHOLD: f64 = 10.0;
/// Two cuts that are not further apart, in images, are a single one: the sharpest. The other
/// is a flash or a change of light.
const FLASH: usize = 4;

/// The sound is only measured: it does not need more. In samples per second.
const SAMPLE_RATE: u32 = 500 * FRAME_RATE;
/// Between the quietest and the loudest images, in decibels. A sound that varies less tells
/// nothing about who speaks.
const LEAST_VARIATION: f64 = 3.0;

/// The least height of a face, in fraction of the image: the smaller ones are far away.
const SMALLEST_FACE: f64 = 0.09;
/// Same for the face of a player: a webcam can be small.
const SMALLEST_PLAYER: f64 = 0.04;
/// How far a face can go from an image to the next one, in fraction of the width.
const LONGEST_MOVE: f64 = 0.06;
/// Same, added for each image since the face was seen, up to `MOST_MISSED`.
const MOVE_PER_IMAGE: f64 = 0.01;
const MOST_MISSED: usize = 5;
/// Beyond this number of images, a face that comes back is another one. A longer time would
/// mix up people when a camera held in the hand turns from one to another.
const LONGEST_ABSENCE: usize = FRAME_RATE as usize;
/// A face seen in fewer images is a mistake, unless the shot itself is very short.
const FEWEST_IMAGES: usize = 12;
const LEAST_PRESENCE: f64 = 0.4;

/// The least number of images during which the same view is shown, unless the shot is
/// shorter.
pub(super) const SHORTEST_SEGMENT: usize = FRAME_RATE as usize;

// The numbers of the choice of a person, down to `CHANGE_COST`, come from a trial on real
// clips. They were set by watching the result.

/// The most a mouth can open or close from an image to the next one, in fraction of the face:
/// beyond, the lips were badly seen.
const LARGEST_OPENING: f64 = 1.25 / FRAME_RATE as f64;
/// How much the lips that move in silence count, compared with the loudest images.
const SILENT_WEIGHT: f64 = 0.3;
/// Added to the activity of everybody, so that a tremor of closed lips does not count.
const STILL: f64 = 0.05 / FRAME_RATE as f64;
/// How long an activity lasts around a movement of the lips: the standard deviation of a
/// Gaussian, in images. The mouth of someone who speaks is still from time to time.
const ACTIVITY_SMOOTHING: f64 = 0.36 * FRAME_RATE as f64;
/// How much the size of a face counts, compared with its activity.
const SIZE_WEIGHT: f64 = 0.35;
/// The most an image can lose by showing someone who is there instead of another. A short
/// reaction then does not gain enough to change the view, however lively it is.
const LARGEST_LOSS: f64 = 0.4;
/// The score of a view that an image cannot show: someone has not come yet or is gone, or two
/// people are too far apart. It is less than any other, and the same for all: the zone does
/// not move when nobody is there.
const NOT_SHOWN: f64 = -10.0;
/// The widest group of two faces shown together, in fraction of the zone: they must not touch
/// its edges.
const WIDEST_PAIR: f64 = 0.9;
/// The least height of a face shown with a larger one, compared with it: a passer-by in the
/// background does not move the zone.
const LEAST_PARTNER: f64 = 0.5;
/// What an image gains by showing two people instead of one, whoever speaks.
const PAIR_GAIN: f64 = 0.1;
/// What a change of view costs, compared with the scores of the images.
const CHANGE_COST: f64 = 0.3 * FRAME_RATE as f64;

/// How much the movements are smoothed: the standard deviation of a Gaussian, in images.
const SMOOTHING: f64 = 0.4 * FRAME_RATE as f64;

/// What was found in the images of a clip. It takes a long time, unlike the choices that
/// [`FramingAnalysis::plan`] makes from it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct FramingAnalysis {
    /// Those of each image, without the smallest ones.
    faces: Vec<Vec<Face>>,
    /// Where the webcam of a player is in each image, if any.
    webcams: Vec<Option<Rectangle>>,
    /// The one of the sound during each image, from 0 to 1.
    loudness: Vec<f64>,
    /// The images that begin a shot, except the first one of the clip.
    cuts: Vec<usize>,
}

/// What the export of a clip shows.
pub(super) struct FramingPlan {
    /// Whether the clip shows a player above the game.
    pub gaming: bool,
    shots: Vec<Shot>,
    /// The images of each segment of the analysis, without the corrections. They follow each
    /// other and cover the whole clip.
    automatic: Vec<Range<usize>>,
    /// Same, with the corrections.
    pub segments: Vec<FramingSegment>,
}

/// Some images in a row of the export that show the same people, in a single shot.
#[derive(Debug)]
pub(super) struct FramingSegment {
    pub images: Range<usize>,
    pub layout: Layout,
    /// The one that applies to these images.
    pub correction: Option<FramingCorrection>,
    /// Whether the layout is the one of the correction, and not the result of the analysis.
    pub corrected: bool,
    /// Whether two people can be shown one above the other.
    pub can_split: bool,
}

/// What the analysis shows in a part of a shot, whatever its images are.
#[derive(Debug, Clone, Copy)]
enum Target {
    Still,
    /// The place of a view in the list of the shot.
    View(usize),
    Split(ShownPair),
    Gaming,
}

#[derive(Debug, Clone)]
pub(super) enum Layout {
    /// There is no face to follow.
    Still,
    /// Where the zone stands in each image, from 0 (left) to 1 (right).
    Full(Vec<f64>),
    /// The top half, then the bottom one.
    Split([Half; 2]),
    /// The player, then the game.
    Gaming([Half; 2]),
}

impl Layout {
    /// Only keeps these images, counted from the first one of the layout.
    fn part(&self, images: Range<usize>) -> Self {
        let part_of = |halves: &[Half; 2]| {
            halves.each_ref().map(|half| Half {
                corners: half.corners[images.clone()].to_vec(),
                ..*half
            })
        };
        match self {
            Self::Still => Self::Still,
            Self::Split(halves) => Self::Split(part_of(halves)),
            Self::Gaming(halves) => Self::Gaming(part_of(halves)),
            Self::Full(positions) => Self::Full(positions[images].to_vec()),
        }
    }

    /// Stands still during this number of images, as in the last image of the layout or else as
    /// in its first one.
    fn still_from(&self, last: bool, images: usize) -> Self {
        let length = match self {
            Self::Still => return Self::Still,
            Self::Full(positions) => positions.len(),
            Self::Split([half, _]) | Self::Gaming([half, _]) => half.corners.len(),
        };
        let image = if last { length - 1 } else { 0 };
        let still = |halves: &[Half; 2]| {
            halves.each_ref().map(|half| Half {
                corners: vec![half.corners[image]; images],
                ..*half
            })
        };
        match self {
            Self::Still => Self::Still,
            Self::Full(positions) => Self::Full(vec![positions[image]; images]),
            Self::Split(halves) => Self::Split(still(halves)),
            Self::Gaming(halves) => Self::Gaming(still(halves)),
        }
    }
}

/// Images in a row of the export that are drawn in the same way.
#[derive(Debug)]
pub(super) enum Passage<'a> {
    /// The position of the zone in each image, from 0 (left) to 1 (right).
    Full(Vec<f64>),
    /// What the top half shows, then the bottom one.
    Split(&'a [Half; 2]),
}

impl Passage<'_> {
    pub(super) fn images(&self) -> usize {
        match self {
            Self::Full(positions) => positions.len(),
            Self::Split([top, _]) => top.corners.len(),
        }
    }
}

impl FramingAnalysis {
    /// Chooses what each image of the clip shows. `ratio` is the width of the source compared
    /// with its height.
    pub(super) fn plan(&self, clip: &Clip, ratio: f64) -> FramingPlan {
        let faces: Vec<Vec<Face>> = self.faces.iter().map(|faces| without_far(faces)).collect();
        let mut shots = Vec::new();
        let mut start = 0;
        for end in self.cuts.iter().copied().chain([self.faces.len()]) {
            // A cut on the first image changes nothing.
            if end > start {
                shots.push(Shot::new(
                    start,
                    &faces[start..end],
                    &self.loudness[start..end],
                    ratio,
                ));
                start = end;
            }
        }
        // For each segment, its shot and its images in the clip.
        let mut automatic: Vec<(&Shot, Range<usize>, Target, Layout)> = Vec::new();
        let is_game = clip.framing.gaming.is_enabled(&self.webcams);
        let gaming = Gaming::new(&clip.framing.gaming, &self.webcams, &self.faces, ratio);
        for shot in &shots {
            let segments = if is_game {
                shot.play(&gaming)
            } else if clip.framing.split_screen {
                shot.split()
            } else {
                shot.follow_speaker(0..shot.images)
            };
            let segments = segments.into_iter();
            automatic.extend(segments.map(|(images, target)| {
                let layout = shot.show(target, images.clone(), &gaming);
                (shot, shot.in_clip(images), target, layout)
            }));
        }

        let ranges: Vec<_> = automatic
            .iter()
            .map(|(_, images, _, _)| images.clone())
            .collect();
        let corrections = framing_correction::find_images(clip, &ranges, &self.cuts);
        // The result of the analysis in these images.
        let part_of = |images: Range<usize>| {
            automatic
                .iter()
                .filter_map(move |(shot, segment, _, layout)| {
                    let part = common_part(segment, &images);
                    if part.is_empty() {
                        return None;
                    }
                    let kept = part.start - segment.start..part.end - segment.start;
                    Some((*shot, part, layout.part(kept)))
                })
        };
        // What each image shows, with the correction that applies to it and whether it is possible.
        let mut shown = Vec::new();
        let mut end = 0;
        for (images, correction) in corrections {
            shown.extend(part_of(end..images.start).map(|part| (part, None, false)));
            end = images.end;
            // For each shot, its images and what the correction shows in them, if possible.
            let mut chosen: Vec<(&Shot, Range<usize>, Option<Layout>)> = Vec::new();
            for shot in &shots {
                let part = common_part(&shot.in_clip(0..shot.images), &images);
                if part.is_empty() {
                    continue;
                }
                let part_of_shot = shot.in_shot(part.clone());
                let layout = match correction.shown {
                    CorrectedView::Automatic { time } => {
                        let image = self.closest_image(time, clip.start);
                        let mut segments = automatic.iter();
                        let origin = segments.find(|(_, images, _, _)| images.contains(&image));
                        origin.map(|(origin, images, target, layout)| {
                            if origin.start == shot.start {
                                return shot.show(*target, part_of_shot, &gaming);
                            }
                            // The end of the segment that is the closest to these images.
                            let nearest = layout.still_from(part.start >= images.end, part.len());
                            shot.show_like(*target, &nearest, part_of_shot, &gaming)
                                .unwrap_or(nearest)
                        })
                    }
                    CorrectedView::Gaming => Some(shot.show(Target::Gaming, part_of_shot, &gaming)),
                    _ => shot.correct(&correction.shown, clip.start, part_of_shot),
                };
                chosen.push((shot, part, layout));
            }
            // Where it is not possible, the zone stays as it is in the closest shot.
            for index in 0..chosen.len() {
                if chosen[index].2.is_some() {
                    continue;
                }
                let images = chosen[index].1.len();
                let before = chosen[..index].iter().rev();
                let before = before.filter_map(|(_, _, layout)| layout.as_ref()).next();
                let after = chosen[index + 1..].iter();
                let after = after.filter_map(|(_, _, layout)| layout.as_ref()).next();
                chosen[index].2 = before
                    .map(|layout| layout.still_from(true, images))
                    .or(after.map(|layout| layout.still_from(false, images)));
            }
            for (shot, part, layout) in chosen {
                let corrected = layout.is_some();
                let parts = match layout {
                    Some(layout) => vec![(shot, part, layout)],
                    None => part_of(part).collect(),
                };
                let parts = parts.into_iter();
                shown.extend(parts.map(|part| (part, Some(correction.clone()), corrected)));
            }
        }
        shown.extend(part_of(end..self.faces.len()).map(|part| (part, None, false)));
        let segments = shown
            .into_iter()
            .map(
                |((shot, images, layout), correction, corrected)| FramingSegment {
                    can_split: shot.force_split(shot.in_shot(images.clone())).is_some(),
                    images,
                    layout,
                    correction,
                    corrected,
                },
            )
            .collect();
        FramingPlan {
            gaming: is_game,
            shots,
            automatic: ranges,
            segments,
        }
    }

    /// Returns the image of the clip that shows this time, in seconds from the beginning of the
    /// source, or the closest one.
    fn closest_image(&self, time: f64, clip_start: f64) -> usize {
        let last = self.faces.len().saturating_sub(1);
        framing_correction::image_at(time, clip_start).min(last)
    }

    /// Where the webcam of a player is in each image: its left and top sides, its width and its
    /// height.
    pub(super) fn webcams(&self) -> Vec<Option<[f64; 4]>> {
        let sides = |webcam: Rectangle| [webcam.left, webcam.top, webcam.width, webcam.height];
        self.webcams
            .iter()
            .map(|webcam| webcam.map(sides))
            .collect()
    }
}

/// Leaves out the faces that are too far away to be followed.
fn without_far(faces: &[Face]) -> Vec<Face> {
    let faces = faces.iter().copied();
    faces.filter(|face| face.height >= SMALLEST_FACE).collect()
}

fn common_part(a: &Range<usize>, b: &Range<usize>) -> Range<usize> {
    a.start.max(b.start)..a.end.min(b.end)
}

impl FramingPlan {
    /// Puts together the segments in a row that show the same correction, which may go over the
    /// cuts of the source. Returns the places of the segments of each framing.
    pub(super) fn framings(&self) -> Vec<Range<usize>> {
        let continues = |a: &FramingSegment, b: &FramingSegment| {
            a.corrected && b.corrected && a.correction == b.correction
        };
        let mut end = 0;
        let framings = self.segments.chunk_by(continues);
        framings
            .map(|segments| {
                end += segments.len();
                end - segments.len()..end
            })
            .collect()
    }

    /// Returns the first image of a shot of the source that is one image away at most.
    pub(super) fn cut_near(&self, image: usize) -> Option<usize> {
        let mut starts = self.shots.iter().map(|shot| shot.start);
        starts.find(|start| start.abs_diff(image) <= 1)
    }

    /// Returns the images of a framing, given by the places of its segments.
    pub(super) fn images(&self, framing: &Range<usize>) -> Range<usize> {
        self.segments[framing.start].images.start..self.segments[framing.end - 1].images.end
    }

    /// Returns the images of the segment of the analysis that holds this one, or of the last one.
    pub(super) fn automatic_segment(&self, image: usize) -> Range<usize> {
        let mut segments = self.automatic.iter();
        let found = segments.find(|segment| segment.contains(&image));
        found.or(self.automatic.last()).cloned().unwrap_or_default()
    }

    /// Returns what the export shows, from its first image to its last one. `without_face` is
    /// the position of the zone in the shots where there is no face.
    pub(super) fn passages(&self, without_face: f64) -> Vec<Passage<'_>> {
        let mut passages = Vec::new();
        for segment in &self.segments {
            let positions = match &segment.layout {
                Layout::Still => vec![without_face; segment.images.len()],
                Layout::Full(positions) => positions.clone(),
                Layout::Split(halves) | Layout::Gaming(halves) => {
                    passages.push(Passage::Split(halves));
                    continue;
                }
            };
            match passages.last_mut() {
                Some(Passage::Full(previous)) => previous.extend(positions),
                _ => passages.push(Passage::Full(positions)),
            }
        }
        passages
    }

    /// Returns the people of each shot, with the images of the clip where each one is, and
    /// their face in each of these images.
    pub(super) fn people(&self) -> impl Iterator<Item = (Range<usize>, Vec<Face>)> {
        self.shots.iter().flat_map(|shot| {
            shot.people.iter().map(|person| {
                let presence = person.presence();
                let faces = presence.clone().map(|image| person.last_seen(image).1);
                (shot.in_clip(presence), faces.collect())
            })
        })
    }
}

/// Analyses as many images as the export will have, from `start` in seconds. The image must be
/// wider than the zone. `dir` receives temporary files, and `on_progress` a ratio from 0 to 1.
/// The error is a technical report.
pub(super) async fn analyse(
    ffmpeg: &Path,
    detector: &Arc<dyn FaceDetector>,
    source: &Source,
    start: f64,
    images: u32,
    dir: &Path,
    on_progress: impl Fn(f64),
) -> Result<FramingAnalysis, String> {
    let height = source.height.min(ANALYSIS_HEIGHT);
    let ratio = source.ratio();
    let width = (f64::from(height) * ratio).round() as u32;
    let cuts = dir.join("cuts.txt");
    // These are the images of the export, chosen in the same way: a cut found here is at the
    // same place there. The threshold is meant for YUV images: the scores of RGB ones, which
    // the detection needs, are lower.
    let filter = format!(
        "fps={FRAME_RATE}:start_time=0,tpad=stop_mode=clone:stop=-1,scale={width}:{height},\
         format=yuv420p,scdet,metadata=print:key=lavfi.scd.score:file={}",
        media_tools::filter_value(&cuts)
    );
    let mut child = Command::new(ffmpeg)
        .args(["-v", "error", "-nostdin", "-noaccurate_seek", "-ss"])
        .arg(start.to_string())
        .arg("-i")
        .arg(&source.path)
        .args(["-map", "0:V:0", "-vf", &filter])
        .args(["-frames:v", &images.to_string()])
        .args(["-pix_fmt", "bgra", "-f", "rawvideo", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| error.to_string())?;
    let mut output = child.stdout.take().expect("stdout is piped");
    let mut stderr = child.stderr.take().expect("stderr is piped");

    let size = (width as usize, height as usize);
    // An image is read while the faces are searched in the previous one.
    let (sender, mut receiver) = mpsc::channel(1);
    let read = async move {
        loop {
            let mut pixels = vec![0; size.0 * size.1 * BYTES_PER_PIXEL];
            // Fails at the end of the clip, or when the detection stopped.
            if output.read_exact(&mut pixels).await.is_err() || sender.send(pixels).await.is_err() {
                return;
            }
        }
    };
    let detect = async move {
        let mut faces: Vec<Vec<Face>> = Vec::new();
        let mut edges: Vec<Edges> = Vec::new();
        while let Some(pixels) = receiver.recv().await {
            let detector = detector.clone();
            let time = faces.len() as f64 / f64::from(FRAME_RATE);
            let looked_at = faces.len().is_multiple_of(webcam::STEP);
            let found = tokio::task::spawn_blocking(move || {
                let image = Image {
                    width: size.0,
                    height: size.1,
                    pixels: &pixels,
                    time,
                };
                let edges = looked_at.then(|| Edges::new(&image));
                detector.detect(&image).map(|faces| (faces, edges))
            });
            let (mut found, new_edges) = found.await.map_err(|error| error.to_string())??;
            edges.extend(new_edges);
            found.retain(|face| face.height >= SMALLEST_PLAYER);
            faces.push(found);
            on_progress(faces.len() as f64 / f64::from(images));
        }
        Ok::<_, String>((faces, edges))
    };
    let mut log = Vec::new();
    // Read together: FFmpeg would wait if one of the pipes were full.
    let ((), found, _) = tokio::join!(read, detect, stderr.read_to_end(&mut log));
    let (faces, edges) = found?;
    let status = child.wait().await.map_err(|error| error.to_string())?;
    if !status.success() || faces.len() != images as usize {
        let report = media_tools::describe_failure(&log, status);
        return Err(format!("{} images sur {images}\n{report}", faces.len()));
    }
    let cuts = fs::read_to_string(cuts).map_err(|error| error.to_string())?;
    let mut cuts = read_cuts(&cuts);
    // FFmpeg may have looked at one more image.
    cuts.retain(|cut| *cut < faces.len());
    let loudness = if source.has_audio {
        measure_loudness(ffmpeg, source, start, faces.len()).await?
    } else {
        vec![1.0; faces.len()]
    };
    let search = {
        let cuts = cuts.clone();
        move || (webcam::track(&edges, &faces, &cuts, ratio), faces)
    };
    let found = tokio::task::spawn_blocking(search).await;
    let (webcams, faces) = found.map_err(|error| error.to_string())?;
    Ok(FramingAnalysis {
        faces,
        webcams,
        loudness,
        cuts,
    })
}

/// Returns the loudness of the sound during each image, from 0 for the quietest ones of the
/// clip to 1 for the loudest. The error is a technical report.
async fn measure_loudness(
    ffmpeg: &Path,
    source: &Source,
    start: f64,
    images: usize,
) -> Result<Vec<f64>, String> {
    let duration = images as f64 / f64::from(FRAME_RATE);
    let output = Command::new(ffmpeg)
        .args(["-v", "error", "-nostdin", "-noaccurate_seek", "-ss"])
        .arg(start.to_string())
        .arg("-i")
        .arg(&source.path)
        .args(["-map", "0:a:0", "-af", &audio_filter(SAMPLE_RATE, duration)])
        .args(["-ac", "1", "-ar", &SAMPLE_RATE.to_string()])
        .args(["-f", "s16le", "pipe:1"])
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(media_tools::describe_failure(&output.stderr, output.status));
    }
    let samples: Vec<f64> = output
        .stdout
        .as_chunks()
        .0
        .iter()
        .map(|sample| f64::from(i16::from_le_bytes(*sample)))
        .collect();
    let mut decibels: Vec<f64> = samples
        .chunks((SAMPLE_RATE / FRAME_RATE) as usize)
        .map(|samples| {
            let power = samples.iter().map(|sample| sample * sample).sum::<f64>();
            10.0 * (1.0 + power / samples.len() as f64).log10()
        })
        .collect();
    // The sound may be one sample shorter than the image.
    decibels.resize(images, decibels.last().copied().unwrap_or(0.0));

    let mut sorted = decibels.clone();
    sorted.sort_by(f64::total_cmp);
    // Neither a click nor a short silence changes the scale.
    let quietest = sorted[images / 10];
    let range = sorted[images * 9 / 10] - quietest;
    if range < LEAST_VARIATION {
        return Ok(vec![1.0; images]);
    }
    let loudness = decibels.iter();
    Ok(loudness
        .map(|level| ((level - quietest) / range).clamp(0.0, 1.0))
        .collect())
}

/// Reads the images that begin a shot. The report holds two lines for each image, such as
/// `frame:42 pts:42 pts_time:1.4` then `lavfi.scd.score=0.512`.
fn read_cuts(report: &str) -> Vec<usize> {
    let mut cuts: Vec<(usize, f64)> = Vec::new();
    let mut image = 0;
    for line in report.lines() {
        if let Some(rest) = line.strip_prefix("frame:") {
            let number = rest.split_whitespace().next();
            image = number.and_then(|text| text.parse().ok()).unwrap_or(image);
        }
        let score = line.strip_prefix("lavfi.scd.score=");
        let Some(score) = score.and_then(|text| text.parse::<f64>().ok()) else {
            continue;
        };
        if score < CUT_THRESHOLD {
            continue;
        }
        match cuts.last_mut() {
            Some(last) if image - last.0 <= FLASH => {
                if score > last.1 {
                    *last = (image, score);
                }
            }
            _ => cuts.push((image, score)),
        }
    }
    cuts.into_iter().map(|(image, _)| image).collect()
}

/// The people of a shot and what the zone can show of them. Its images are counted from its
/// first one.
struct Shot {
    /// Its first image in the clip.
    start: usize,
    images: usize,
    people: Vec<Person>,
    /// The one of each person, in the same order, then those of two people together.
    views: Vec<View>,
    /// How active each person is in each image, compared with the others.
    activities: Vec<Vec<f64>>,
    /// Those who are in the image together.
    pairs: Vec<Duo>,
    ratio: f64,
    /// Width of the zone, in fraction of the one of the image.
    zone: f64,
}

impl Shot {
    /// `faces` and `loudness` hold those of each image, and `ratio` is the width of the image
    /// compared with its height.
    fn new(start: usize, faces: &[Vec<Face>], loudness: &[f64], ratio: f64) -> Self {
        let people = find_people(faces, ratio);
        let zone = ZONE_RATIO / ratio;
        let mut views: Vec<View> = people.iter().map(|person| person.view(loudness)).collect();
        // The scores are logarithms. Limiting their differences suits the choice of a single
        // person, but hides who is the second most active one.
        let activity = |view: &View| view.scores.iter().map(|score| score.exp()).collect();
        let activities = views.iter().map(activity).collect();
        limit_losses(&mut views);
        for (index, a) in people.iter().enumerate() {
            for (other, b) in people.iter().enumerate().skip(index + 1) {
                views.extend(view_together((a, &views[index]), (b, &views[other]), zone));
            }
        }
        Self {
            start,
            images: faces.len(),
            pairs: split_screen::find_pairs(&people, ratio, faces.len()),
            people,
            views,
            activities,
            ratio,
            zone,
        }
    }

    fn in_clip(&self, images: Range<usize>) -> Range<usize> {
        self.start + images.start..self.start + images.end
    }

    fn in_shot(&self, images: Range<usize>) -> Range<usize> {
        images.start - self.start..images.end - self.start
    }

    /// Shows the person who speaks during these images.
    fn follow_speaker(&self, images: Range<usize>) -> Vec<(Range<usize>, Target)> {
        if self.people.is_empty() {
            return vec![(images, Target::Still)];
        }
        choose(&self.views, images)
            .into_iter()
            .map(|(view, images)| (images, Target::View(view)))
            .collect()
    }

    /// What these images look like with this target, which the analysis chose for this shot.
    fn show(&self, target: Target, images: Range<usize>, gaming: &Gaming) -> Layout {
        match target {
            Target::Still => Layout::Still,
            Target::View(view) => self.follow(view, images),
            Target::Split(shown) => {
                Layout::Split(shown.halves(&self.people, &self.pairs, self.ratio, images))
            }
            Target::Gaming => Layout::Gaming(gaming.zones(self.in_clip(images))),
        }
    }

    /// Same with a target that the analysis chose for another shot, where the zone stood as in
    /// `nearest`. Returns `None` when there is nobody to show.
    fn show_like(
        &self,
        target: Target,
        nearest: &Layout,
        images: Range<usize>,
        gaming: &Gaming,
    ) -> Option<Layout> {
        match (target, nearest) {
            (Target::View(_), Layout::Full(positions)) => {
                let centre = positions[0] * (1.0 - self.zone) + self.zone / 2.0;
                let person = self.closest_person(images.start, centre, 0.5)?;
                Some(self.follow(person, images))
            }
            (Target::Split(_), _) => self.force_split(images).map(Layout::Split),
            (Target::Gaming, _) => Some(self.show(target, images, gaming)),
            _ => None,
        }
    }

    fn follow(&self, view: usize, images: Range<usize>) -> Layout {
        Layout::Full(positions(&self.views[view].centres[images], self.zone))
    }

    /// Shows two people as long as it is possible, and the person who speaks otherwise.
    fn split(&self) -> Vec<(Range<usize>, Target)> {
        let mut segments = Vec::new();
        let mut end = 0;
        let passages =
            split_screen::find_passages(&self.people, &self.pairs, &self.activities, self.ratio);
        for passage in passages {
            if passage.images.start > end {
                segments.extend(self.follow_speaker(end..passage.images.start));
            }
            end = passage.images.end;
            segments.push((passage.images, Target::Split(passage.shown)));
        }
        if end < self.images {
            segments.extend(self.follow_speaker(end..self.images));
        }
        segments
    }

    /// Shows a player above the game where there is a webcam, and the person who speaks elsewhere.
    fn play(&self, gaming: &Gaming) -> Vec<(Range<usize>, Target)> {
        let mut segments = Vec::new();
        let mut end = 0;
        for images in gaming.find_images(self.in_clip(0..self.images)) {
            let images = self.in_shot(images);
            if images.start > end {
                segments.extend(self.follow_speaker(end..images.start));
            }
            end = images.end;
            segments.push((images, Target::Gaming));
        }
        if end < self.images {
            segments.extend(self.follow_speaker(end..self.images));
        }
        segments
    }

    /// Shows what the user chose during these images. Returns `None` when it is not possible, or
    /// when it does not depend on the people of the shot.
    /// `clip_start` is in seconds from the beginning of the source.
    fn correct(
        &self,
        shown: &CorrectedView,
        clip_start: f64,
        images: Range<usize>,
    ) -> Option<Layout> {
        match *shown {
            CorrectedView::Position { position } => {
                Some(Layout::Full(vec![position; images.len()]))
            }
            CorrectedView::Split => self.force_split(images).map(Layout::Split),
            CorrectedView::Person { time, x, y } => {
                let image = framing_correction::image_at(time, clip_start);
                // The time may be in another shot, or outside the clip.
                let image = image.saturating_sub(self.start).min(self.images - 1);
                let person = self.closest_person(image, x, y)?;
                Some(self.follow(person, images))
            }
            CorrectedView::Gaming | CorrectedView::Automatic { .. } => None,
        }
    }

    fn force_split(&self, images: Range<usize>) -> Option<[Half; 2]> {
        split_screen::force(
            &self.people,
            &self.pairs,
            &self.activities,
            self.ratio,
            images,
        )
    }

    /// The person whose face is the closest to this point of an image. Those who are there come
    /// first.
    fn closest_person(&self, image: usize, x: f64, y: f64) -> Option<usize> {
        let point = Face {
            left: x,
            top: y,
            width: 0.0,
            height: 0.0,
            mouth: None,
        };
        let key = |person: &usize| {
            let person = &self.people[*person];
            let absent = !person.presence().contains(&image);
            let (_, face) = person.last_seen(image);
            (absent, distance(&point, face, self.ratio))
        };
        (0..self.people.len()).min_by(|a, b| {
            let (a, b) = (key(a), key(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        })
    }
}

/// Where the zone stands to follow these centres, smoothly and without any delay. It never
/// leaves the image. `zone` is its width, in fraction of the one of the image.
fn positions(centres: &[f64], zone: f64) -> Vec<f64> {
    smooth_movement(centres)
        .into_iter()
        .map(|centre| ((centre - zone / 2.0) / (1.0 - zone)).clamp(0.0, 1.0))
        .collect()
}

/// Follows a face without its tremor, and without any delay.
pub(super) fn smooth_movement(values: &[f64]) -> Vec<f64> {
    smooth(values, SMOOTHING)
}

/// What the zone can show during a shot: a person, or two who fit in it.
struct View {
    /// How much each image of the shot gains by showing it.
    scores: Vec<f64>,
    /// Its middle in each image, in fraction of the width.
    centres: Vec<f64>,
}

/// Returns `None` when the two people never fit in the zone, or are too different.
fn view_together(
    (a, view_a): (&Person, &View),
    (b, view_b): (&Person, &View),
    zone: f64,
) -> Option<View> {
    let (height_a, height_b) = (a.height(), b.height());
    if height_a.min(height_b) < LEAST_PARTNER * height_a.max(height_b) {
        return None;
    }
    let (presence_a, presence_b) = (a.presence(), b.presence());
    // Whether they fit in each image, and the middle of the two faces.
    let together: Vec<(bool, f64)> = (0..view_a.scores.len())
        .map(|image| {
            let (_, face_a) = a.last_seen(image);
            let (_, face_b) = b.last_seen(image);
            let left = face_a.left.min(face_b.left);
            let right = (face_a.left + face_a.width).max(face_b.left + face_b.width);
            let fit = presence_a.contains(&image)
                && presence_b.contains(&image)
                && right - left <= WIDEST_PAIR * zone;
            (fit, (left + right) / 2.0)
        })
        .collect();
    if !together.iter().any(|(fit, _)| *fit) {
        return None;
    }
    // A passage may go on for a moment after they separate: it then follows the one who
    // matters most, instead of the space between them.
    let apart = |view: &View| -> f64 {
        let images = view.scores.iter().zip(&together);
        images
            .filter(|(_, (fit, _))| !fit)
            .map(|(score, _)| score)
            .sum()
    };
    let remaining = if apart(view_a) >= apart(view_b) {
        view_a
    } else {
        view_b
    };
    let images = together.into_iter().enumerate();
    let (scores, centres) = images
        .map(|(image, (fit, middle))| {
            let best = view_a.scores[image].max(view_b.scores[image]);
            if fit {
                (best + PAIR_GAIN, middle)
            } else if best > NOT_SHOWN {
                (NOT_SHOWN, remaining.centres[image])
            } else {
                // Nobody is there: the zone does not move.
                (NOT_SHOWN, middle)
            }
        })
        .unzip();
    Some(View { scores, centres })
}

/// Raises the scores that are too far from the best one of their image.
fn limit_losses(views: &mut [View]) {
    let images = views.first().map_or(0, |view| view.scores.len());
    for image in 0..images {
        let scores = views.iter().map(|view| view.scores[image]);
        let best = scores.fold(NOT_SHOWN, f64::max);
        for view in views.iter_mut() {
            let score = &mut view.scores[image];
            if *score > NOT_SHOWN {
                *score = score.max(best - LARGEST_LOSS);
            }
        }
    }
}

/// The same face in the images of a shot, at least one, with the number of each image.
pub(super) struct Person(Vec<(usize, Face)>);

impl Person {
    /// From the first image to the last one, even if the face is not seen in between.
    pub(super) fn presence(&self) -> Range<usize> {
        self.0[0].0..self.0[self.0.len() - 1].0 + 1
    }

    /// The last time the face was seen before the end of this image, or else the first time.
    pub(super) fn last_seen(&self, image: usize) -> &(usize, Face) {
        let seen = self.0.partition_point(|(seen, _)| *seen <= image);
        &self.0[seen.saturating_sub(1)]
    }

    /// How much the lips move around each image of the shot, above all when there is sound.
    fn activity(&self, loudness: &[f64]) -> Vec<f64> {
        let mut movements = vec![0.0; loudness.len()];
        for pair in self.0.windows(2) {
            let [(before, previous), (after, next)] = [pair[0], pair[1]];
            // A face that is seen now and then, such as a profile, has lips that jump from a
            // place to another: only two images in a row can be compared.
            if after == before + 1
                && let (Some(previous), Some(next)) = (previous.mouth, next.mouth)
            {
                movements[after] = (next - previous).abs().min(LARGEST_OPENING);
            }
        }
        for (movement, loudness) in movements.iter_mut().zip(loudness) {
            *movement *= SILENT_WEIGHT + (1.0 - SILENT_WEIGHT) * loudness;
        }
        smooth(&movements, ACTIVITY_SMOOTHING)
    }

    /// On average.
    fn height(&self) -> f64 {
        self.0.iter().map(|(_, face)| face.height).sum::<f64>() / self.0.len() as f64
    }

    /// The zone keeps its place when the face is not seen.
    fn view(&self, loudness: &[f64]) -> View {
        let presence = self.presence();
        let activity = self.activity(loudness).into_iter().enumerate();
        let (scores, centres) = activity
            .map(|(image, activity)| {
                let (_, face) = self.last_seen(image);
                let score = if presence.contains(&image) {
                    (activity + STILL).ln() + SIZE_WEIGHT * face.height.ln()
                } else {
                    NOT_SHOWN
                };
                (score, face.left + face.width / 2.0)
            })
            .unzip();
        View { scores, centres }
    }
}

/// Puts together the faces that are close from an image to the next one. There is nobody when
/// they are all seen too briefly.
fn find_people(faces: &[Vec<Face>], ratio: f64) -> Vec<Person> {
    let mut people: Vec<Person> = Vec::new();
    for (image, faces) in faces.iter().enumerate() {
        let mut faces: Vec<Face> = faces.clone();
        faces.sort_by(|a, b| b.height.total_cmp(&a.height));
        for face in faces {
            let closest = people
                .iter_mut()
                .filter_map(|person| {
                    let (seen, last) = person.0[person.0.len() - 1];
                    let missed = image - seen;
                    // Already recognized in this image, or gone.
                    if missed == 0 || missed > LONGEST_ABSENCE {
                        return None;
                    }
                    let distance = distance(&face, &last, ratio);
                    let longest = LONGEST_MOVE + MOVE_PER_IMAGE * missed.min(MOST_MISSED) as f64;
                    (distance < longest).then_some((distance, person))
                })
                .min_by(|(a, _), (b, _)| a.total_cmp(b));
            match closest {
                Some((_, person)) => person.0.push((image, face)),
                None => people.push(Person(vec![(image, face)])),
            }
        }
    }
    let fewest = (FEWEST_IMAGES as f64).min(faces.len() as f64 * LEAST_PRESENCE);
    people.retain(|person| person.0.len() as f64 >= fewest);
    people
}

/// Between the centres of two faces, in fraction of the width of the image.
fn distance(a: &Face, b: &Face, ratio: f64) -> f64 {
    let across = (a.left + a.width / 2.0) - (b.left + b.width / 2.0);
    let down = (a.top + a.height / 2.0) - (b.top + b.height / 2.0);
    across.hypot(down / ratio)
}

/// Tells which view is shown in each part of these images of a shot. They are all considered at
/// once: a change must gain more than it costs.
fn choose(views: &[View], images: Range<usize>) -> Vec<(usize, Range<usize>)> {
    let mut segments: Vec<(usize, Range<usize>)> = Vec::new();
    for (image, view) in images.clone().zip(best_path(views, images)) {
        match segments.last_mut() {
            Some((current, range)) if *current == view => range.end = image + 1,
            _ => segments.push((view, image..image + 1)),
        }
    }
    while segments.len() > 1 {
        let length = |index: &usize| segments[*index].1.len();
        let shortest = (0..segments.len()).min_by_key(length).expect("not empty");
        if length(&shortest) >= SHORTEST_SEGMENT {
            break;
        }
        let (_, range) = segments.remove(shortest);
        // It goes to the neighbour that suits these images best.
        let before = shortest.checked_sub(1);
        let after = (shortest < segments.len()).then_some(shortest);
        let neighbours = before.into_iter().chain(after);
        let gain =
            |index: &usize| -> f64 { views[segments[*index].0].scores[range.clone()].iter().sum() };
        let heir = neighbours
            .max_by(|a, b| gain(a).total_cmp(&gain(b)))
            .expect("there were two segments");
        let kept = &mut segments[heir].1;
        *kept = kept.start.min(range.start)..kept.end.max(range.end);
        // The neighbours may be the same view.
        if let (Some(before), Some(after)) = (before, after)
            && segments[before].0 == segments[after].0
        {
            segments[before].1.end = segments[after].1.end;
            segments.remove(after);
        }
    }
    segments
}

/// Returns the view shown in each image so that the total of the scores, less the cost of the
/// changes, is the highest. This is the Viterbi algorithm.
fn best_path(views: &[View], images: Range<usize>) -> Vec<usize> {
    let best = |totals: &[f64]| {
        (0..totals.len())
            .max_by(|a, b| totals[*a].total_cmp(&totals[*b]))
            .expect("there is a view")
    };
    // The best total of the paths that end with each view.
    let mut totals = vec![0.0; views.len()];
    // Which one comes before each view in these paths, for each image.
    let mut previous: Vec<Vec<usize>> = Vec::new();
    for image in images {
        let leader = best(&totals);
        let change = totals[leader] - CHANGE_COST;
        let origins = totals.iter().enumerate();
        let origins = origins.map(|(view, total)| if *total >= change { view } else { leader });
        previous.push(origins.collect());
        for (view, total) in views.iter().zip(&mut totals) {
            *total = total.max(change) + view.scores[image];
        }
    }
    let mut view = best(&totals);
    let mut path = vec![view; previous.len()];
    for (image, origins) in previous.iter().enumerate().rev() {
        path[image] = view;
        view = origins[view];
    }
    path
}

/// Each value becomes an average of its neighbours, before and after it alike. The first and
/// the last ones are repeated. `deviation` is the one of a Gaussian, in images.
pub(super) fn smooth(values: &[f64], deviation: f64) -> Vec<f64> {
    let reach = (3.0 * deviation) as isize;
    let weights: Vec<f64> = (-reach..=reach)
        .map(|distance| (-0.5 * (distance as f64 / deviation).powi(2)).exp())
        .collect();
    let total: f64 = weights.iter().sum();
    let last = values.len() as isize - 1;
    (0..=last)
        .map(|index| {
            let neighbours =
                (index - reach..=index + reach).map(|i| values[i.clamp(0, last) as usize]);
            let sum: f64 = neighbours
                .zip(&weights)
                .map(|(value, weight)| value * weight)
                .sum();
            sum / total
        })
        .collect()
}

/// What an analysis was made from: it is still valid when nothing here has changed.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Subject {
    version: u32,
    source: PathBuf,
    /// Another file may take the place of the source. In bytes.
    size: Option<u64>,
    /// In milliseconds since 1970.
    modified: Option<u64>,
    start: f64,
    end: f64,
}

impl Subject {
    pub(super) fn new(source: &Source, clip: &Clip) -> Self {
        let file = fs::metadata(&source.path).ok();
        let modified = file.as_ref().and_then(|file| file.modified().ok());
        Self {
            version: VERSION,
            source: source.path.clone(),
            size: file.map(|file| file.len()),
            modified: modified
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|elapsed| elapsed.as_millis() as u64),
            start: clip.start,
            end: clip.end,
        }
    }
}

/// The last analysis of each clip, in the application data. Without it, the analysis is only
/// made again: no failure is reported.
pub(super) struct SavedAnalyses {
    dir: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct SavedAnalysis<Analysis> {
    // Borrowed to be written, owned when it is read.
    subject: Subject,
    analysis: Analysis,
}

impl SavedAnalyses {
    pub(super) fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("analyses"),
        }
    }

    pub(super) fn find(&self, clip_id: &str, subject: &Subject) -> Option<FramingAnalysis> {
        let bytes = fs::read(self.path(clip_id)).ok()?;
        let saved: SavedAnalysis<FramingAnalysis> = serde_json::from_slice(&bytes).ok()?;
        (saved.subject == *subject).then_some(saved.analysis)
    }

    pub(super) fn save(&self, clip_id: &str, subject: Subject, analysis: &FramingAnalysis) {
        let _ = storage::write_json(&self.path(clip_id), &SavedAnalysis { subject, analysis });
    }

    pub(super) fn forget(&self, clip_id: &str) {
        // Usually there is nothing to delete.
        let _ = fs::remove_file(self.path(clip_id));
    }

    fn path(&self, clip_id: &str) -> PathBuf {
        self.dir.join(format!("{clip_id}.json"))
    }
}
