//! Moves the time at which a clip goes from a framing to the next one. The passage that grows
//! keeps what it shows, and its neighbour becomes shorter.

use std::cmp::Ordering;
use std::ops::{Range, RangeInclusive};

use super::clip::Clip;
use super::framing_analysis::{FramingPlan, SHORTEST_SEGMENT};
use super::framing_correction::{self, CorrectedView, FramingCorrection, image_at};
use super::generation::FRAME_RATE;

/// The least number of images of a framing that the user makes shorter: it can still be seen, and
/// its change can still be grabbed.
const SHORTEST_CHOICE: usize = FRAME_RATE as usize / 5;

/// The images where the framing at this place in [`FramingPlan::framings`] can begin, or `None`
/// when it cannot move. Neither this framing nor the previous one becomes shorter than
/// `SHORTEST_CHOICE`, or than it already is.
pub(super) fn possible_starts(plan: &FramingPlan, index: usize) -> Option<RangeInclusive<usize>> {
    let framings = plan.framings();
    let next = plan.images(framings.get(index)?);
    let previous = plan.images(&framings[index.checked_sub(1)?]);
    let first = previous.start + previous.len().min(SHORTEST_CHOICE);
    let last = next.end - next.len().min(SHORTEST_CHOICE);
    (first < last).then_some(first..=last)
}

/// Returns the corrections of the clip once the framing that begins at `from` begins at `to`, or
/// as close as possible. The times are in seconds from the beginning of the source. Returns
/// `None` when nothing moves.
pub(super) fn move_change(
    clip: &Clip,
    plan: &FramingPlan,
    from: f64,
    to: f64,
) -> Option<Vec<FramingCorrection>> {
    if !from.is_finite() || !to.is_finite() {
        return None;
    }
    let from = image_at(from, clip.start);
    let framings = plan.framings();
    let index = framings
        .iter()
        .position(|framing| plan.images(framing).start == from)?;
    let starts = possible_starts(plan, index)?;
    let to = image_at(to, clip.start).clamp(*starts.start(), *starts.end());
    // The corrections begin exactly on a cut when they are next to it.
    let cut = plan.cut_near(to).filter(|cut| starts.contains(cut));
    let to = cut.unwrap_or(to);
    let time = |image: usize| clip.start + image as f64 / f64::from(FRAME_RATE);
    let (grown, reduced, gap) = match to.cmp(&from) {
        Ordering::Equal => return None,
        Ordering::Greater => (&framings[index - 1], &framings[index], from..to),
        Ordering::Less => (&framings[index], &framings[index - 1], to..from),
    };
    let grown_images = plan.images(grown);
    // They all have the same correction, if any.
    let grown = &plan.segments[grown.start];
    let images = grown_images.start.min(gap.start)..grown_images.end.max(gap.end);
    // What the analysis shows in the middle of these images.
    let hold = |images: &Range<usize>| CorrectedView::Automatic {
        time: time(images.start + images.len() / 2),
    };
    let (mut start, mut end) = (time(images.start), time(images.end));
    let mut corrections = clip.framing.corrections.clone();

    let shown = match &grown.correction {
        Some(correction) if grown.corrected => {
            // It may go beyond the clip: only the side that moves changes.
            if gap.end == images.end {
                start = start.min(correction.start);
            } else {
                end = end.max(correction.end);
            }
            Some(correction.shown)
        }
        _ => {
            let automatic = plan.automatic_segment(grown_images.start);
            // The analysis already shows the same thing there.
            let is_enough = automatic.start <= gap.start && gap.end <= automatic.end;
            (!is_enough).then(|| hold(&grown_images))
        }
    };
    match shown {
        Some(shown) => {
            framing_correction::add(&mut corrections, FramingCorrection { start, end, shown });
        }
        None => framing_correction::clear(&mut corrections, time(gap.start), time(gap.end)),
    }
    // A correction takes the rest of an automatic segment when this is too short, unless the
    // user wants it.
    let reduced_images = plan.images(reduced);
    let rest = if reduced_images.start < gap.start {
        reduced_images.start..gap.start
    } else {
        gap.end..reduced_images.end
    };
    if !plan.segments[reduced.start].corrected && rest.len() < SHORTEST_SEGMENT {
        let rest = FramingCorrection {
            start: time(rest.start),
            end: time(rest.end),
            shown: hold(&reduced_images),
        };
        framing_correction::add(&mut corrections, rest);
    }
    // Those that only show what the analysis does are no longer needed.
    corrections.retain(|correction| {
        let CorrectedView::Automatic { time } = correction.shown else {
            return true;
        };
        let automatic = plan.automatic_segment(image_at(time, clip.start));
        let start = image_at(correction.start, clip.start);
        let end = image_at(correction.end, clip.start);
        let is_inside = automatic.start <= start && end <= automatic.end;
        // The rest of a segment is not shown when it is too short.
        let is_seen = end - start >= SHORTEST_SEGMENT.min(automatic.len());
        !(is_inside && is_seen)
    });
    Some(corrections)
}
