//! What the user chose to show during a part of a clip, in place of the result of the analysis.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::clip::Clip;
use super::framing_analysis::SHORTEST_SEGMENT;
use super::generation::FRAME_RATE;

/// A shorter correction, in seconds, would not last for a whole image.
const SHORTEST: f64 = 1.0 / FRAME_RATE as f64;

/// The corrections of a clip never overlap, and are sorted. They may go beyond the limits of
/// the clip, which can change: what is outside has no effect, but is kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FramingCorrection {
    /// In seconds from the beginning of the source.
    pub start: f64,
    pub end: f64,
    pub shown: CorrectedView,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CorrectedView {
    /// The person whose face is the closest to this point at this time, in seconds from the
    /// beginning of the source. The point is in fractions of the image, from its top left
    /// corner. It is still valid after another analysis, unlike a number.
    Person { time: f64, x: f64, y: f64 },
    /// Two people, one above the other.
    Split,
    /// The player above the game, with the zones of the clip.
    Gaming,
    /// The zone stands at this position, from 0 (left) to 1 (right).
    Position { position: f64 },
    /// What the analysis shows at this time, in seconds from the beginning of the source: the
    /// user only made it last longer.
    Automatic { time: f64 },
}

/// Adds a correction, which takes the place of the others where they overlap. An empty one
/// changes nothing.
pub(super) fn add(corrections: &mut Vec<FramingCorrection>, mut added: FramingCorrection) {
    if added.end <= added.start {
        return;
    }
    if let CorrectedView::Position { position } = &mut added.shown {
        *position = position.clamp(0.0, 1.0);
    }
    clear(corrections, added.start, added.end);
    corrections.push(added);
    corrections.sort_by(|a, b| a.start.total_cmp(&b.start));
}

/// Leaves no correction between these times, in seconds from the beginning of the source.
pub(super) fn clear(corrections: &mut Vec<FramingCorrection>, start: f64, end: f64) {
    let previous = std::mem::take(corrections);
    for correction in previous {
        let before = FramingCorrection {
            end: correction.end.min(start),
            ..correction.clone()
        };
        let after = FramingCorrection {
            start: correction.start.max(end),
            ..correction
        };
        let remaining = [before, after].into_iter();
        corrections.extend(remaining.filter(|part| part.end - part.start >= SHORTEST));
    }
}

/// Returns which image of the export shows this time, or the first one when it is before the
/// clip. The times are in seconds from the beginning of the source.
pub(super) fn image_at(time: f64, clip_start: f64) -> usize {
    // A negative number becomes 0.
    ((time - clip_start) * f64::from(FRAME_RATE)).round() as usize
}

/// Returns the images of the export that each correction changes, in order.
///
/// The limits of the clip and the choices of the analysis may have changed since the correction
/// was made. It then goes up to a cut that is one image away. It also takes what remains of an
/// automatic segment when this is too short to be seen: `segments` are the automatic ones, which
/// never go over a cut.
pub(super) fn find_images<'a>(
    clip: &'a Clip,
    segments: &[Range<usize>],
    cuts: &[usize],
) -> Vec<(Range<usize>, &'a FramingCorrection)> {
    let images = segments.last().map_or(0, |segment| segment.end);
    let find = |time: f64| {
        let image = image_at(time, clip.start).min(images);
        let cut = cuts.iter().find(|cut| cut.abs_diff(image) <= 1);
        cut.copied().unwrap_or(image)
    };
    let corrections = clip.framing.corrections.iter();
    let mut found: Vec<_> = corrections
        .map(|correction| (find(correction.start)..find(correction.end), correction))
        .filter(|(range, _)| !range.is_empty())
        .collect();
    let mut free = 0;
    for index in 0..found.len() {
        let next = found.get(index + 1).map_or(images, |(next, _)| next.start);
        let range = &mut found[index].0;
        let holds = |image: usize| segments.iter().find(|segment| segment.contains(&image));
        if let Some(segment) = holds(range.start) {
            let start = segment.start.max(free);
            if range.start - start < SHORTEST_SEGMENT {
                range.start = start;
            }
        }
        if let Some(segment) = holds(range.end - 1) {
            let end = segment.end.min(next);
            if end - range.end < SHORTEST_SEGMENT {
                range.end = end;
            }
        }
        free = range.end;
    }
    found
}
