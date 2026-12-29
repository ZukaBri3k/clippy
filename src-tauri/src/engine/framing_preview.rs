//! What the export of a clip will show, for the player to show it over the source.

use serde::Serialize;

use super::clip::Clip;
use super::framing::ZONE_RATIO;
use super::framing_analysis::{FramingAnalysis, Layout};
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
}

/// A part of the clip that shows the same people.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FramingPassage {
    /// In seconds from the beginning of the source.
    pub start: f64,
    pub end: f64,
    pub layout: FramingLayout,
    /// The parts of the source that are shown: a single one, or the top half then the bottom
    /// one in split screen.
    pub zones: Vec<MovingZone>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FramingLayout {
    /// There is no face: the zone stands at the position chosen by the user.
    WithoutFace,
    Full,
    Split,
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
        let mut images = 0;
        let time = |images: usize| clip.start + images as f64 / f64::from(FRAME_RATE);
        let segments = analysis.segments(clip.framing.split_screen).iter();
        let mut passages: Vec<FramingPassage> = segments
            .map(|segment| {
                let start = time(images);
                images += segment.images;
                let (layout, zones) = match &segment.layout {
                    Layout::Still => {
                        let positions = vec![clip.framing.position; segment.images];
                        let zone = MovingZone::full(&positions, ratio);
                        (FramingLayout::WithoutFace, vec![zone])
                    }
                    Layout::Full { positions } => {
                        let zone = MovingZone::full(positions, ratio);
                        (FramingLayout::Full, vec![zone])
                    }
                    Layout::Split { top, bottom } => {
                        let zones = [top, bottom].map(|half| MovingZone::half(half, ratio));
                        (FramingLayout::Split, zones.into())
                    }
                };
                FramingPassage {
                    start,
                    end: time(images),
                    layout,
                    zones,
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
