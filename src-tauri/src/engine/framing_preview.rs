//! What the export of a clip will show, for the player to show it over the source.

use serde::Serialize;

use super::clip::Clip;
use super::framing::ZONE_RATIO;
use super::framing_analysis::{FramingAnalysis, Layout};
use super::framing_change::possible_starts;
use super::framing_correction::FramingCorrection;
use super::generation::FRAME_RATE;
use super::source::Source;
use super::split_screen::Half;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FramingPreview {
    /// How many images of the export there are in a second.
    pub frame_rate: u32,
    /// They follow each other and cover the whole clip.
    pub passages: Vec<FramingPassage>,
    /// Those who can be chosen for a correction. Someone has another entry in each shot.
    pub people: Vec<VisiblePerson>,
    /// Whether the clip shows a player above the game.
    pub gaming: bool,
    /// Where the webcam of the player was found in each image of the export, if any: its left
    /// and top sides, its width and its height, in fractions of the image of the source.
    pub webcams: Vec<Option<[f64; 4]>>,
}

/// A part of the clip that shows the same people.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FramingPassage {
    /// In seconds from the beginning of the source.
    pub start: f64,
    pub end: f64,
    /// Whether it only goes on with the framing of the previous one, after a cut of the source.
    pub continues: bool,
    /// The earliest and the latest times at which its framing can begin instead. `None` for the
    /// first one, for those that continue, and when there is no room to move.
    pub start_range: Option<(f64, f64)>,
    pub layout: FramingLayout,
    /// The parts of the source that are shown: a single one, or the top half then the bottom
    /// one in split screen.
    pub zones: Vec<MovingZone>,
    /// The one that applies to this passage. Its limits may be wider.
    pub correction: Option<FramingCorrection>,
    /// Whether the passage shows what the correction asks for. When this is not possible, it
    /// shows the result of the analysis.
    pub corrected: bool,
    /// Whether a correction can show two people one above the other.
    pub can_split: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisiblePerson {
    /// In the export, from 0.
    pub first_image: usize,
    /// Where the face is in each image from there: its left and top sides, its width and its
    /// height, in fractions of the image of the source.
    pub faces: Vec<[f64; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FramingLayout {
    /// There is no face: the zone stands at the position chosen by the user.
    WithoutFace,
    Full,
    Split,
    /// The player above the game.
    Gaming,
}

/// A zone that moves but keeps its size, in fractions of the image of the source.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MovingZone {
    pub width: f64,
    pub height: f64,
    /// Its left and top sides in each image of the export.
    pub corners: Vec<(f64, f64)>,
}

impl FramingPreview {
    /// The image must be wider than the zone.
    pub(super) fn new(analysis: &FramingAnalysis, source: &Source, clip: &Clip) -> Self {
        let ratio = source.ratio();
        let plan = analysis.plan(clip, ratio);
        let time = |images: usize| clip.start + images as f64 / f64::from(FRAME_RATE);
        let people = plan.people().map(|(images, faces)| VisiblePerson {
            first_image: images.start,
            faces: faces
                .iter()
                .map(|face| [face.left, face.top, face.width, face.height])
                .collect(),
        });
        let people = people.collect();
        // For each segment, whether it continues, and where its framing can begin.
        let mut starts = Vec::new();
        for (index, segments) in plan.framings().into_iter().enumerate() {
            let range = possible_starts(&plan, index);
            let range = range.map(|range| (time(*range.start()), time(*range.end())));
            starts.push((false, range));
            starts.extend(segments.skip(1).map(|_| (true, None)));
        }
        let segments = plan.segments.into_iter().zip(starts);
        let mut passages: Vec<FramingPassage> = segments
            .map(|(segment, (continues, start_range))| {
                let (layout, zones) = match &segment.layout {
                    Layout::Still => {
                        let positions = vec![clip.framing.position; segment.images.len()];
                        let zone = MovingZone::full(&positions, ratio);
                        (FramingLayout::WithoutFace, vec![zone])
                    }
                    Layout::Full(positions) => {
                        let zone = MovingZone::full(positions, ratio);
                        (FramingLayout::Full, vec![zone])
                    }
                    Layout::Split(halves) => {
                        let zones = halves.each_ref().map(|half| MovingZone::half(half, ratio));
                        (FramingLayout::Split, zones.into())
                    }
                    Layout::Gaming(halves) => {
                        let zones = halves.each_ref().map(|half| MovingZone::half(half, ratio));
                        (FramingLayout::Gaming, zones.into())
                    }
                };
                FramingPassage {
                    start: time(segment.images.start),
                    end: time(segment.images.end),
                    continues,
                    start_range,
                    layout,
                    zones,
                    correction: segment.correction,
                    corrected: segment.corrected,
                    can_split: segment.can_split,
                }
            })
            .collect();
        // The export has a whole number of images.
        if let Some(last) = passages.last_mut() {
            last.end = clip.end;
        }
        Self {
            frame_rate: FRAME_RATE,
            passages,
            people,
            gaming: plan.gaming,
            webcams: analysis.webcams(),
        }
    }
}

impl MovingZone {
    /// `positions` go from 0 (left) to 1 (right), and `ratio` is the one of the source.
    fn full(positions: &[f64], ratio: f64) -> Self {
        let width = ZONE_RATIO / ratio;
        let corners = positions.iter();
        Self {
            width,
            height: 1.0,
            corners: corners
                .map(|position| (position * (1.0 - width), 0.0))
                .collect(),
        }
    }

    fn half(half: &Half, ratio: f64) -> Self {
        Self {
            width: half.width(ratio),
            height: half.height,
            corners: half.corners.clone(),
        }
    }
}
