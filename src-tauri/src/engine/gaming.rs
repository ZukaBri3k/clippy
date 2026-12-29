//! Decides when a player is shown above the game, and which part of the image each one takes.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::faces::Face;
use super::framing_analysis::{SHORTEST_SEGMENT, smooth};
use super::split_screen::Half;
use super::webcam::{Rectangle, median_face};

/// The height of the webcam in the export, in fraction of it: the game takes the rest.
const WEBCAM_SHARE: f64 = 0.4;

/// The least share of the images of a clip where a webcam is seen, for this clip to be a game.
const LEAST_SEEN: f64 = 0.5;
/// The largest height of the zone of the webcam, compared with the one of the face: the player
/// would be too small when the webcam shows the whole room.
const MOST_ROOM: f64 = 3.0;
/// Where the middle of the face stands in the height of this zone, from its top: the hair is seen.
const FACE_LEVEL: f64 = 0.55;
/// The height of the zone of the webcam in the corner of the image, when nothing was found.
const UNKNOWN_WEBCAM: f64 = 0.35;
/// How far the middle of the game can be from the one of the image, to leave out the webcam. In
/// fraction of the width: what matters in a game is in the middle.
const LARGEST_SHIFT: f64 = 0.2;
/// What is left between the webcam and the zone of the game, for the frame of the webcam. In
/// fraction of the width.
const MARGIN: f64 = 0.02;
/// The least height of a zone, in fraction of the image.
const SMALLEST_ZONE: f64 = 0.05;
/// How much the movements of a zoom are smoothed: the standard deviation of a Gaussian, in
/// images.
const SMOOTHING: f64 = 1.5;

/// Whether a clip shows a player above the game, and what the user chose to show of them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GamingSettings {
    /// `None` until the user chooses: only when a webcam is found in the image.
    pub enabled: Option<bool>,
    /// The part of the image that shows the player. `None` for the one that was found.
    pub webcam: Option<GamingZone>,
    /// The part of the image that shows the game. `None` for the middle of the image.
    pub game: Option<GamingZone>,
}

/// A zone chosen by the user, in fractions of the image from its top left corner. Its width is
/// the one that suits the export.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GamingZone {
    pub left: f64,
    pub top: f64,
    pub height: f64,
    /// Where the webcam was found in the image that the user was looking at: its left and top
    /// sides, its width and its height. The zone of the player follows it in the other images.
    #[serde(default)]
    pub around: Option<[f64; 4]>,
}

impl GamingSettings {
    /// Whether the clip is a game, by the choice of the user or else by what its images show.
    pub(super) fn is_enabled(&self, webcams: &[Option<Rectangle>]) -> bool {
        self.enabled.unwrap_or_else(|| is_game(webcams))
    }

    /// Without the numbers that mean nothing, and with zones that are inside the image.
    pub(super) fn within_image(self) -> Self {
        let zone = |zone: Option<GamingZone>| {
            let zone = zone?;
            let around = zone.around.filter(|[left, top, width, height]| {
                let usable = [left, top, width, height]
                    .iter()
                    .all(|side| side.is_finite());
                usable && *width > 0.0 && *height > 0.0
            });
            let sides = [zone.left, zone.top, zone.height];
            sides
                .iter()
                .all(|side| side.is_finite())
                .then_some(GamingZone {
                    left: zone.left.clamp(0.0, 1.0),
                    top: zone.top.clamp(0.0, 1.0),
                    height: zone.height.clamp(SMALLEST_ZONE, 1.0),
                    around,
                })
        };
        Self {
            enabled: self.enabled,
            webcam: zone(self.webcam),
            game: zone(self.game),
        }
    }
}

/// What a clip that shows a game keeps of its images.
pub(super) struct Gaming<'a> {
    /// Where the webcam is in each image.
    webcams: &'a [Option<Rectangle>],
    webcam: GamingZone,
    game: Option<GamingZone>,
    /// Of the source: its width compared with its height.
    ratio: f64,
    /// A webcam was found in an image at least.
    found: bool,
}

/// Whether a webcam is seen often enough for this to be a game.
fn is_game(webcams: &[Option<Rectangle>]) -> bool {
    let seen = webcams.iter().flatten().count();
    seen > 0 && seen as f64 >= webcams.len() as f64 * LEAST_SEEN
}

impl<'a> Gaming<'a> {
    /// `faces` holds those of each image. Whether the clip is a game does not matter.
    pub(super) fn new(
        settings: &GamingSettings,
        webcams: &'a [Option<Rectangle>],
        faces: &[Vec<Face>],
        ratio: f64,
    ) -> Self {
        let webcam = settings.webcam;
        Self {
            webcams,
            webcam: webcam.unwrap_or_else(|| find_player(webcams, faces, ratio)),
            game: settings.game,
            ratio,
            found: webcams.iter().any(Option::is_some),
        }
    }

    /// Returns the images of a shot that show the player above the game. The webcam may only
    /// appear in some of them.
    pub(super) fn find_images(&self, shot: Range<usize>) -> Vec<Range<usize>> {
        if !self.found {
            return vec![shot];
        }
        let shortest = SHORTEST_SEGMENT.min(shot.len());
        let mut end = shot.start;
        let runs = self.webcams[shot].chunk_by(|a, b| a.is_some() == b.is_some());
        runs.filter_map(|run| {
            end += run.len();
            (run[0].is_some() && run.len() >= shortest).then_some(end - run.len()..end)
        })
        .collect()
    }

    /// Returns the zone of the player, then the one of the game, in these images.
    pub(super) fn zones(&self, images: Range<usize>) -> [Half; 2] {
        let webcams = &self.webcams[images];
        [self.player(webcams), self.game(webcams)]
    }

    fn player(&self, webcams: &[Option<Rectangle>]) -> Half {
        let zone = self.webcam;
        // How the webcam has changed since the zone was chosen.
        let moves = |webcam: &Option<Rectangle>| Some((Rectangle::from(zone.around?), (*webcam)?));
        let zoom = |webcam: &Option<Rectangle>| {
            let (before, now) = moves(webcam)?;
            Some((now.height / before.height).min(now.width / before.width))
        };
        // The zone keeps its size when the image is zoomed in: the player becomes larger, as in
        // the source. A smaller webcam needs a smaller zone.
        let smallest = webcams.iter().filter_map(zoom).fold(1.0, f64::min);
        let mut half = Half {
            share: WEBCAM_SHARE,
            height: zone.height * smallest,
            corners: Vec::new(),
        };
        half.height = half
            .height
            .max(SMALLEST_ZONE)
            .min(self.largest_height(half.ratio()));
        let first_width = zone.height * half.ratio() / self.ratio;
        let width = half.width(self.ratio);
        let corners = webcams.iter().map(|webcam| {
            let centre = (zone.left + first_width / 2.0, zone.top + zone.height / 2.0);
            let Some((before, now)) = moves(webcam) else {
                return (centre.0 - width / 2.0, centre.1 - half.height / 2.0);
            };
            // Someone may want more than the webcam.
            let inside = zone.left >= before.left - f64::EPSILON
                && zone.top >= before.top - f64::EPSILON
                && zone.left + first_width <= before.left + before.width + f64::EPSILON
                && zone.top + zone.height <= before.top + before.height + f64::EPSILON;
            let place = |centre: f64, from: f64, size: f64, to: f64, new: f64, zone: f64| {
                let start = to + (centre - from) / size * new - zone / 2.0;
                if inside {
                    start.min(to + new - zone).max(to)
                } else {
                    start
                }
            };
            (
                place(
                    centre.0,
                    before.left,
                    before.width,
                    now.left,
                    now.width,
                    width,
                ),
                place(
                    centre.1,
                    before.top,
                    before.height,
                    now.top,
                    now.height,
                    half.height,
                ),
            )
        });
        half.corners = within_image(corners.collect(), (width, half.height));
        half
    }

    fn game(&self, webcams: &[Option<Rectangle>]) -> Half {
        let mut half = Half {
            share: 1.0 - WEBCAM_SHARE,
            height: 1.0,
            corners: Vec::new(),
        };
        let largest = self.largest_height(half.ratio());
        half.height = self.game.map_or(largest, |zone| zone.height.min(largest));
        let width = half.width(self.ratio);
        let corners = webcams.iter().map(|webcam| {
            if let Some(zone) = self.game {
                return (zone.left, zone.top);
            }
            let centred = (1.0 - width) / 2.0;
            let top = (1.0 - half.height) / 2.0;
            let Some(webcam) = webcam else {
                return (centred, top);
            };
            // The player is not shown twice, if possible.
            let (left, right) = (webcam.left, webcam.left + webcam.width);
            let beside = if left + right < 1.0 {
                centred.max(right + MARGIN).min(1.0 - width)
            } else {
                centred.min(left - MARGIN - width).max(0.0)
            };
            if (beside - centred).abs() <= LARGEST_SHIFT {
                (beside, top)
            } else {
                (centred, top)
            }
        });
        half.corners = within_image(corners.collect(), (width, half.height));
        half
    }

    /// The largest height of a zone of this format, in fraction of the image.
    fn largest_height(&self, format: f64) -> f64 {
        (self.ratio / format).min(1.0)
    }
}

/// Smooths the moves of a zone of this size, which never leaves the image.
fn within_image(corners: Vec<(f64, f64)>, size: (f64, f64)) -> Vec<(f64, f64)> {
    let (lefts, tops): (Vec<f64>, Vec<f64>) = corners.into_iter().unzip();
    let along = |places: &[f64], size: f64| {
        let places = smooth(places, SMOOTHING).into_iter();
        places.map(move |place| place.min(1.0 - size).max(0.0))
    };
    along(&lefts, size.0).zip(along(&tops, size.1)).collect()
}

/// Returns the zone that shows the player best: in the webcam that was found, or else around
/// a small face.
fn find_player(webcams: &[Option<Rectangle>], faces: &[Vec<Face>], ratio: f64) -> GamingZone {
    let format = Half::ratio_of(WEBCAM_SHARE);
    let webcam = median(webcams);
    // The faces are compared with the webcam where it usually is.
    let usual = |image: usize| match (webcam, webcams[image]) {
        (Some(usual), Some(webcam)) => webcam.is_close_to(&usual),
        (found, _) => found.is_none(),
    };
    let images = faces.iter().enumerate();
    let faces: Vec<Face> = images
        .filter(|(image, _)| usual(*image))
        .filter_map(|(_, faces)| {
            let inside = |face: &&Face| {
                let (x, y) = (face.left + face.width / 2.0, face.top + face.height / 2.0);
                webcam.is_none_or(|webcam| webcam.contains(x, y))
            };
            // Without any webcam, the player is seldom in the middle: the characters of the game are.
            let from_middle = |face: &Face| (face.left + face.width / 2.0 - 0.5).abs();
            let faces = faces.iter().filter(inside);
            faces
                .max_by(|a, b| from_middle(a).total_cmp(&from_middle(b)))
                .copied()
        })
        .collect();
    let face = (!faces.is_empty()).then(|| median_face(&faces));
    let bounds = webcam.unwrap_or(Rectangle {
        left: 0.0,
        top: 0.0,
        width: 1.0,
        height: 1.0,
    });
    let largest = bounds.height.min(bounds.width * ratio / format);
    let height = match face {
        Some(face) => largest.min(MOST_ROOM * face.height),
        None if webcam.is_none() => UNKNOWN_WEBCAM.min(largest),
        None => largest,
    };
    let width = height * format / ratio;
    let (left, top) = match (face, webcam) {
        (Some(face), _) => (
            face.left + (face.width - width) / 2.0,
            face.top + face.height / 2.0 - height * FACE_LEVEL,
        ),
        (None, Some(webcam)) => (
            webcam.left + (webcam.width - width) / 2.0,
            webcam.top + (webcam.height - height) / 2.0,
        ),
        (None, None) => (0.0, 0.0),
    };
    GamingZone {
        left: left
            .min(bounds.left + bounds.width - width)
            .max(bounds.left),
        top: top.min(bounds.top + bounds.height - height).max(bounds.top),
        height,
        around: webcam.map(|webcam| [webcam.left, webcam.top, webcam.width, webcam.height]),
    }
}

/// Where the webcam usually is.
fn median(webcams: &[Option<Rectangle>]) -> Option<Rectangle> {
    let found: Vec<Rectangle> = webcams.iter().flatten().copied().collect();
    let median = |value: fn(&Rectangle) -> f64| {
        let mut values: Vec<f64> = found.iter().map(value).collect();
        values.sort_by(f64::total_cmp);
        values.get(values.len() / 2).copied()
    };
    Some(Rectangle {
        left: median(|webcam| webcam.left)?,
        top: median(|webcam| webcam.top)?,
        width: median(|webcam| webcam.width)?,
        height: median(|webcam| webcam.height)?,
    })
}
