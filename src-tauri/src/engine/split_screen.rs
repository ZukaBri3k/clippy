//! Decides when two people of a shot are shown one above the other, and which part of the image
//! each half shows.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::framing_analysis::{Person, SHORTEST_SEGMENT, View, smooth_movement};
use super::generation::FRAME_RATE;

/// The least number of images of a split screen, unless the shot is shorter. A camera that turns
/// from someone to someone else shows them together for a moment: this is not a conversation.
const SHORTEST_SPLIT: usize = 3 * FRAME_RATE as usize / 2;

/// Width of a half, compared with its height.
const HALF_RATIO: f64 = 9.0 / 8.0;
/// The least height of the zone of a half, in fraction of the image: a smaller one would be
/// blurred once enlarged.
const SMALLEST_ZONE: f64 = 0.4;
/// The least height of the zone, compared with the one of the face: the whole head is seen.
const LEAST_ROOM: f64 = 1.6;
/// What is left out on each side of the face of someone who must not be seen, in fraction of its
/// width: the head is wider than the face.
const HEAD_MARGIN: f64 = 0.25;
/// Where the middle of the face stands in the height of a half, from its top. There is some room
/// for the hair, and the subtitles cover neither face.
const FACE_LEVEL: f64 = 0.45;

/// The part of the image that a half shows during a passage. It moves, but keeps its size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Half {
    /// In fraction of the height of the image.
    pub height: f64,
    /// The top left corner of the zone in each image, in fractions of the image.
    pub corners: Vec<(f64, f64)>,
}

/// Images in a row that show the same two people, one above the other.
pub(super) struct SplitPassage {
    pub images: Range<usize>,
    pub top: Half,
    pub bottom: Half,
}

/// The top person, then the bottom one: their places in the list of people.
type Pair = [usize; 2];

/// Returns the passages of a shot in split screen, in order. Between them, there is always
/// enough time for another framing. `views` holds the one of each person.
///
/// The two people who are the most active are chosen for as long as they are there. Others only
/// take their place in the rest of the shot.
pub(super) fn find_passages(people: &[Person], views: &[View], ratio: f64) -> Vec<SplitPassage> {
    if people.len() < 2 {
        return Vec::new();
    }
    let shot = Shot { people, ratio };
    let images = views[0].scores.len();
    let mut pairs = Vec::new();
    for a in 0..people.len() {
        for b in a + 1..people.len() {
            pairs.extend(shot.pair(a, b, images));
        }
    }

    // Which pair is shown in each image, and whether another one could be.
    let mut shown: Vec<Option<usize>> = vec![None; images];
    let mut free = vec![true; images];
    loop {
        let candidates = pairs.iter().enumerate().filter_map(|(index, pair)| {
            let together = common(people, pair.people);
            let usable = |image: usize| {
                together.contains(&image) && free[image] && pair.zones[image].is_some()
            };
            let passages: Vec<Range<usize>> = runs(images, usable)
                .filter(|run| run.len() >= SHORTEST_SPLIT.min(images))
                .collect();
            let activity = |image: usize| -> f64 {
                let scores = pair.people.map(|person| views[person].scores[image].exp());
                scores.iter().sum()
            };
            let total: f64 = passages.iter().cloned().flatten().map(activity).sum();
            (!passages.is_empty()).then_some((index, passages, total))
        });
        let best = candidates.max_by(|(_, _, a), (_, _, b)| a.total_cmp(b));
        let Some((index, passages, _)) = best else {
            break;
        };
        for image in passages.into_iter().flatten() {
            shown[image] = Some(index);
        }
        // When these two are too close to be separated, nobody takes their place.
        free[common(people, pairs[index].people)].fill(false);
    }
    fill_gaps(&mut shown, &pairs);

    let mut passages: Vec<SplitPassage> = Vec::new();
    let mut previous: Option<Pair> = None;
    for passage in same_value_runs(&shown) {
        let Some(index) = shown[passage.start] else {
            continue;
        };
        let mut people = pairs[index].people;
        // Someone who was already shown keeps the same half.
        if previous.is_some_and(|[top, bottom]| people[0] == bottom || people[1] == top) {
            people.reverse();
        }
        previous = Some(people);
        let [top, bottom] = people.map(|person| shot.half(&pairs[index], person, passage.clone()));
        passages.push(SplitPassage {
            images: passage,
            top,
            bottom,
        });
    }
    passages
}

/// Two people of a shot who can be separated for some time. The first one is on the left.
struct PairOfPeople {
    people: Pair,
    /// For each person, those who must not be seen in the same half.
    excluded: [Vec<usize>; 2],
    /// The largest height of the zone of each person in each image. `None` when their zones
    /// would be too small.
    zones: Vec<Option<[f64; 2]>>,
}

struct Shot<'a> {
    people: &'a [Person],
    ratio: f64,
}

/// A face, in fractions of the height of the image: across and down are then alike.
#[derive(Clone, Copy)]
struct Place {
    centre: f64,
    middle: f64,
    width: f64,
    height: f64,
}

impl Shot<'_> {
    /// Returns `None` when the two people are never in the image together.
    fn pair(&self, a: usize, b: usize, images: usize) -> Option<PairOfPeople> {
        let common = common(self.people, [a, b]);
        if common.is_empty() {
            return None;
        }
        // The distance from someone to someone else, on average.
        let distance = |from: usize, to: usize| -> f64 {
            let images = common.clone();
            let distances = images
                .map(|image| (self.place(from, image).centre - self.place(to, image).centre).abs());
            distances.sum::<f64>() / common.len() as f64
        };
        let gap = |image: usize| self.place(a, image).centre - self.place(b, image).centre;
        let people = if common.clone().map(gap).sum::<f64>() <= 0.0 {
            [a, b]
        } else {
            [b, a]
        };
        let [left, right] = people;
        let mut excluded = [vec![right], vec![left]];
        for other in (0..self.people.len()).filter(|other| !people.contains(other)) {
            // Seen in one half at most: the one of the closest person.
            if distance(left, other) <= distance(right, other) {
                excluded[1].push(other);
            } else {
                excluded[0].push(other);
            }
        }
        let mut pair = PairOfPeople {
            people,
            excluded,
            zones: Vec::new(),
        };
        pair.zones = (0..images)
            .map(|image| {
                // One of the two may be expected for a moment, if the other one is there.
                if !people
                    .iter()
                    .any(|person| self.people[*person].presence().contains(&image))
                {
                    return None;
                }
                let [left, right] = [0, 1].map(|side| self.largest_zone(&pair, side, image));
                Some([left?, right?])
            })
            .collect();
        Some(pair)
    }

    /// Where the face of someone is, or was when it was last seen.
    fn place(&self, person: usize, image: usize) -> Place {
        let (_, face) = self.people[person].last_seen(image);
        Place {
            centre: (face.left + face.width / 2.0) * self.ratio,
            middle: face.top + face.height / 2.0,
            width: face.width * self.ratio,
            height: face.height,
        }
    }

    /// How far a zone around this person can go on each side, from the left of the image.
    fn limits(&self, pair: &PairOfPeople, side: usize, image: usize) -> (f64, f64) {
        let centre = self.place(pair.people[side], image).centre;
        let (mut left, mut right) = (0.0_f64, self.ratio);
        for other in &pair.excluded[side] {
            // Someone else who is not there cannot be seen.
            if !pair.people.contains(other) && !self.people[*other].presence().contains(&image) {
                continue;
            }
            let other = self.place(*other, image);
            let half_width = other.width * (0.5 + HEAD_MARGIN);
            if other.centre < centre {
                left = left.max(other.centre + half_width);
            } else {
                right = right.min(other.centre - half_width);
            }
        }
        (left, right)
    }

    /// The height of the largest zone centred on this person, which stops at the edges of the
    /// image. `None` when it would be too small.
    fn largest_zone(&self, pair: &PairOfPeople, side: usize, image: usize) -> Option<f64> {
        let place = self.place(pair.people[side], image);
        let (left, right) = self.limits(pair, side, image);
        let mut width = self.ratio.min(HALF_RATIO);
        if right < self.ratio {
            width = width.min(right.min(2.0 * (right - place.centre)));
        }
        if left > 0.0 {
            width = width.min((self.ratio - left).min(2.0 * (place.centre - left)));
        }
        let height = width / HALF_RATIO;
        (height >= SMALLEST_ZONE.max(LEAST_ROOM * place.height)).then_some(height)
    }

    /// What the half of this person shows during a passage of the pair.
    fn half(&self, pair: &PairOfPeople, person: usize, passage: Range<usize>) -> Half {
        let side = usize::from(pair.people[1] == person);
        let height = passage
            .clone()
            .filter_map(|image| pair.zones[image])
            .map(|zones| zones[side])
            .fold(1.0, f64::min);
        let width = height * HALF_RATIO;
        let places: Vec<Place> = passage
            .clone()
            .map(|image| self.place(person, image))
            .collect();
        let centres: Vec<f64> = places.iter().map(|place| place.centre).collect();
        let middles: Vec<f64> = places.iter().map(|place| place.middle).collect();
        let centres = smooth_movement(&centres).into_iter();
        let middles = smooth_movement(&middles).into_iter();
        let corners = centres
            .zip(middles)
            .zip(passage)
            .map(|((centre, middle), image)| {
                // The smoothed zone may be a little late: nobody else is seen even then.
                let (first, last) = self.limits(pair, side, image);
                let left = (centre - width / 2.0)
                    .min(last - width)
                    .max(first)
                    .clamp(0.0, self.ratio - width);
                let top = (middle - height * FACE_LEVEL).clamp(0.0, 1.0 - height);
                (left / self.ratio, top)
            })
            .collect();
        Half { height, corners }
    }
}

/// The images where both are there, if any.
fn common(people: &[Person], pair: Pair) -> Range<usize> {
    let [a, b] = pair.map(|person| people[person].presence());
    let start = a.start.max(b.start);
    start..a.end.min(b.end).max(start)
}

/// Leaves enough time for another framing between two passages, and at the ends of the shot. The
/// passages are extended if the people can still be separated, and shortened otherwise.
fn fill_gaps(shown: &mut [Option<usize>], pairs: &[PairOfPeople]) {
    let shortest = SHORTEST_SEGMENT.min(shown.len());
    let find_gaps = |shown: &[Option<usize>]| -> Vec<Range<usize>> {
        let gaps = same_value_runs(shown).into_iter();
        gaps.filter(|run| shown[run.start].is_none() && run.len() < shortest)
            .collect()
    };
    for gap in find_gaps(shown) {
        let extend = |shown: &mut [Option<usize>], from: Option<usize>, image: usize| {
            let pair = from.filter(|pair| pairs[*pair].zones[image].is_some());
            shown[image] = shown[image].or(pair);
            shown[image].is_some()
        };
        let before = gap.start.checked_sub(1).and_then(|image| shown[image]);
        let after = shown.get(gap.end).copied().flatten();
        let _ = gap.clone().all(|image| extend(shown, before, image));
        let _ = gap.rev().all(|image| extend(shown, after, image));
    }
    while let Some(gap) = find_gaps(shown).into_iter().next() {
        let neighbours = same_value_runs(shown).into_iter();
        let longest = neighbours
            .filter(|run| run.end == gap.start || run.start == gap.end)
            .max_by_key(ExactSizeIterator::len)
            .expect("the gap is shorter than the shot");
        let missing = shortest - gap.len();
        let removed = if longest.len() < shortest + missing {
            longest
        } else if longest.end == gap.start {
            longest.end - missing..longest.end
        } else {
            longest.start..longest.start + missing
        };
        shown[removed].fill(None);
    }
}

/// The longest ranges of images in a row for which the condition is true.
fn runs(images: usize, condition: impl Fn(usize) -> bool) -> impl Iterator<Item = Range<usize>> {
    let kept: Vec<bool> = (0..images).map(condition).collect();
    same_value_runs(&kept)
        .into_iter()
        .filter(move |run| kept[run.start])
}

fn same_value_runs<T: PartialEq>(values: &[T]) -> Vec<Range<usize>> {
    let mut start = 0;
    let runs = values.chunk_by(|a, b| a == b);
    runs.map(|run| {
        start += run.len();
        start - run.len()..start
    })
    .collect()
}
