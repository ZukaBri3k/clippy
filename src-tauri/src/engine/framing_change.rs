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

/// Returns the corrections of the clip once the one that begins with the framing at `start`, in
/// seconds from the beginning of the source, shows what the analysis chooses. The limits of the
/// framing do not move, unlike when the correction is only removed. `plan` gives the one of a
/// clip. Returns `None` when there is no such correction.
pub(super) fn reset(
    clip: &Clip,
    plan: impl Fn(&Clip) -> FramingPlan,
    start: f64,
) -> Option<Vec<FramingCorrection>> {
    let current = plan(clip);
    let first = image_at(start, clip.start);
    let framing = start.is_finite().then(|| {
        let mut segments = current.segments.iter();
        segments.find(|segment| segment.images.start == first)
    })??;
    let correction = framing.correction.clone()?;
    // It may go over several segments, but they follow each other.
    let same = current.segments.iter();
    let same = same.filter(|segment| segment.correction.as_ref() == Some(&correction));
    let last = same.map(|segment| segment.images.end).max()?;

    let mut without = clip.clone();
    let corrections = &mut without.framing.corrections;
    corrections.retain(|other| *other != correction);
    let limits: Vec<usize> = {
        let plan = plan(&without);
        let segments = plan.segments.iter();
        segments
            .flat_map(|segment| [segment.images.start, segment.images.end])
            .collect()
    };
    let mut corrections = without.framing.corrections;
    if !limits.contains(&first) || !limits.contains(&last) {
        let middle = (first + last) / 2;
        let time = clip.start + middle as f64 / f64::from(FRAME_RATE);
        let shown = match correction.shown {
            CorrectedView::Automatic { .. } => return None,
            _ => CorrectedView::Automatic { time },
        };
        let held = FramingCorrection {
            shown,
            ..correction
        };
        framing_correction::add(&mut corrections, held);
    }
    Some(corrections)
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
    remove_useless(&mut corrections, clip, plan);
    Some(corrections)
}

/// Removes the corrections that only show what the analysis does, if the framings around them
/// begin and end at the same place without them.
fn remove_useless(corrections: &mut Vec<FramingCorrection>, clip: &Clip, plan: &FramingPlan) {
    let image = |time: f64| image_at(time, clip.start);
    let mut index = 0;
    while index < corrections.len() {
        let correction = &corrections[index];
        let is_useless = if let CorrectedView::Automatic { time } = correction.shown {
            let automatic = plan.automatic_segment(image(time));
            let (start, end) = (image(correction.start), image(correction.end));
            let begins = automatic.start == start
                || automatic.start < start
                    && corrections.iter().any(|other| image(other.end) == start);
            let ends = automatic.end == end
                || automatic.end > end && corrections.iter().any(|other| image(other.start) == end);
            // The rest of a segment is not shown when it is too short.
            begins && ends && end - start >= SHORTEST_SEGMENT.min(automatic.len())
        } else {
            false
        };
        if is_useless {
            corrections.remove(index);
        } else {
            index += 1;
        }
    }
}
