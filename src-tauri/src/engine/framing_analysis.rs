//! Decides where the zone of an automatic framing stands in each image of a clip: it follows
//! the main face, and changes on the cuts of the source.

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
use super::generation::FRAME_RATE;
use super::media_tools;
use super::source::Source;
use super::storage;

/// To be increased when the rules below change: the saved analyses are then made again.
const VERSION: u32 = 1;

/// The faces are searched in smaller images, which is faster.
const ANALYSIS_HEIGHT: u32 = 720;

/// How different two images in a row are on a cut, from 0 to 100.
const CUT_THRESHOLD: f64 = 10.0;
/// Two cuts that are not further apart, in images, are a single one: the sharpest. The other
/// is a flash or a change of light.
const FLASH: usize = 4;

/// The least height of a face, in fraction of the image: the smaller ones are far away.
const SMALLEST_FACE: f64 = 0.09;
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

/// The least number of images during which the same face is followed, unless the shot is
/// shorter.
const SHORTEST_SEGMENT: usize = FRAME_RATE as usize;

/// How much the movements are smoothed: the standard deviation of a Gaussian, in images.
const SMOOTHING: f64 = 0.4 * FRAME_RATE as f64;

/// The segments follow each other and cover the whole clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct FramingAnalysis {
    segments: Vec<FramingSegment>,
}

/// Some images in a row of the export that follow the same face.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct FramingSegment {
    images: usize,
    /// Where the zone stands in each image, from 0 (left) to 1 (right). `None` without any
    /// face.
    positions: Option<Vec<f64>>,
}

impl FramingAnalysis {
    /// Returns the position of the zone in each image of the export. `without_face` is the
    /// one of the shots where there is no face.
    pub(super) fn positions(&self, without_face: f64) -> Vec<f64> {
        let mut positions = Vec::new();
        for segment in &self.segments {
            match &segment.positions {
                Some(followed) => positions.extend(followed),
                None => positions.resize(positions.len() + segment.images, without_face),
            }
        }
        positions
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
    // same place there.
    let filter = format!(
        "fps={FRAME_RATE}:start_time=0,tpad=stop_mode=clone:stop=-1,scale={width}:{height},\
         scdet,metadata=print:key=lavfi.scd.score:file={}",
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
        while let Some(pixels) = receiver.recv().await {
            let detector = detector.clone();
            let time = faces.len() as f64 / f64::from(FRAME_RATE);
            let found = tokio::task::spawn_blocking(move || {
                detector.detect(&Image {
                    width: size.0,
                    height: size.1,
                    pixels: &pixels,
                    time,
                })
            });
            faces.push(found.await.map_err(|error| error.to_string())??);
            on_progress(faces.len() as f64 / f64::from(images));
        }
        Ok::<_, String>(faces)
    };
    let mut log = Vec::new();
    // Read together: FFmpeg would wait if one of the pipes were full.
    let ((), faces, _) = tokio::join!(read, detect, stderr.read_to_end(&mut log));
    let faces = faces?;
    let status = child.wait().await.map_err(|error| error.to_string())?;
    if !status.success() || faces.len() != images as usize {
        let report = media_tools::describe_failure(&log, status);
        return Err(format!("{} images sur {images}\n{report}", faces.len()));
    }
    let cuts = fs::read_to_string(cuts).map_err(|error| error.to_string())?;
    let mut cuts = read_cuts(&cuts);
    // FFmpeg may have looked at one more image.
    cuts.retain(|cut| *cut < faces.len());
    Ok(follow(&faces, &cuts, ratio))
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

/// `faces` holds those of each image, and `ratio` is the width of the image compared with its
/// height.
fn follow(faces: &[Vec<Face>], cuts: &[usize], ratio: f64) -> FramingAnalysis {
    let mut segments = Vec::new();
    let mut start = 0;
    for end in cuts.iter().copied().chain([faces.len()]) {
        // A cut on the first image changes nothing.
        if end > start {
            segments.extend(follow_shot(&faces[start..end], ratio));
            start = end;
        }
    }
    FramingAnalysis { segments }
}

fn follow_shot(faces: &[Vec<Face>], ratio: f64) -> Vec<FramingSegment> {
    let people = find_people(faces, ratio);
    if people.is_empty() {
        return vec![FramingSegment {
            images: faces.len(),
            positions: None,
        }];
    }
    let segments = choose(&people, faces.len()).into_iter();
    segments
        .map(|(person, images)| FramingSegment {
            images: images.len(),
            positions: Some(people[person].positions(images, ratio)),
        })
        .collect()
}

/// The same face in the images of a shot, at least one, with the number of each image.
struct Person(Vec<(usize, Face)>);

impl Person {
    /// From the first image to the last one, even if the face is not seen in between.
    fn presence(&self) -> Range<usize> {
        self.0[0].0..self.0[self.0.len() - 1].0 + 1
    }

    /// The person seen the longest and the largest is the main one.
    fn importance(&self) -> f64 {
        self.0.iter().map(|(_, face)| face.height).sum()
    }

    /// Where the zone stands to follow this face, smoothly and without any delay. It keeps its
    /// place when the face is not seen, and never leaves the image.
    fn positions(&self, images: Range<usize>, ratio: f64) -> Vec<f64> {
        let centres: Vec<f64> = images
            .map(|image| {
                let seen = self.0.partition_point(|(seen, _)| *seen <= image);
                let (_, face) = self.0[seen.saturating_sub(1)];
                face.left + face.width / 2.0
            })
            .collect();
        let zone = ZONE_RATIO / ratio;
        smooth(&centres)
            .into_iter()
            .map(|centre| ((centre - zone / 2.0) / (1.0 - zone)).clamp(0.0, 1.0))
            .collect()
    }
}

/// Puts together the faces that are close from an image to the next one. There is nobody when
/// they are all too small, or seen too briefly.
fn find_people(faces: &[Vec<Face>], ratio: f64) -> Vec<Person> {
    let mut people: Vec<Person> = Vec::new();
    for (image, faces) in faces.iter().enumerate() {
        let mut faces: Vec<Face> = faces.clone();
        faces.retain(|face| face.height >= SMALLEST_FACE);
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

/// Tells who is followed in a shot of this number of images. It is the main person, and the
/// next ones only while the main one is not there.
fn choose(people: &[Person], images: usize) -> Vec<(usize, Range<usize>)> {
    let mut by_importance: Vec<usize> = (0..people.len()).collect();
    by_importance.sort_by(|a, b| {
        let importance = |person: &usize| people[*person].importance();
        importance(b).total_cmp(&importance(a))
    });
    let mut segments: Vec<(usize, Range<usize>)> = Vec::new();
    for image in 0..images {
        let present = |person: &&usize| people[**person].presence().contains(&image);
        let chosen = by_importance.iter().find(present).copied();
        match segments.last_mut() {
            // When nobody is there, the zone stays where it is.
            Some((person, range)) if chosen.is_none_or(|chosen| chosen == *person) => {
                range.end = image + 1;
            }
            Some(_) => segments.extend(chosen.map(|person| (person, image..image + 1))),
            // Before the first face, the zone is already at its place.
            None => segments.extend(chosen.map(|person| (person, 0..image + 1))),
        }
    }
    let rank = |person: usize| by_importance.iter().position(|other| *other == person);
    while segments.len() > 1 {
        let length = |index: &usize| segments[*index].1.len();
        let shortest = (0..segments.len()).min_by_key(length).expect("not empty");
        if length(&shortest) >= SHORTEST_SEGMENT {
            break;
        }
        let (_, range) = segments.remove(shortest);
        // It goes to the most important of its neighbours.
        let before = shortest.checked_sub(1);
        let after = (shortest < segments.len()).then_some(shortest);
        let neighbours = before.into_iter().chain(after);
        let heir = neighbours
            .min_by_key(|index| rank(segments[*index].0))
            .expect("there were two segments");
        let kept = &mut segments[heir].1;
        *kept = kept.start.min(range.start)..kept.end.max(range.end);
        // The neighbours may be the same person.
        if let (Some(before), Some(after)) = (before, after)
            && segments[before].0 == segments[after].0
        {
            segments[before].1.end = segments[after].1.end;
            segments.remove(after);
        }
    }
    segments
}

/// Each value becomes an average of its neighbours, before and after it alike. The first and
/// the last ones are repeated.
fn smooth(values: &[f64]) -> Vec<f64> {
    let reach = (3.0 * SMOOTHING) as isize;
    let weights: Vec<f64> = (-reach..=reach)
        .map(|distance| (-0.5 * (distance as f64 / SMOOTHING).powi(2)).exp())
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
