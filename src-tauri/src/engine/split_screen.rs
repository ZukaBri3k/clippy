//! Decides when two people of a shot are shown one above the other, and which part of the image
//! each half shows.

use std::ops::Range;

use super::framing::ZONE_RATIO;
use super::framing_analysis::{Person, SHORTEST_SEGMENT, smooth_movement};
use super::generation::FRAME_RATE;

/// The least number of images of a split screen, unless the shot is shorter. A camera that turns
/// from someone to someone else shows them together for a moment: this is not a conversation.
const SHORTEST_SPLIT: usize = 3 * FRAME_RATE as usize / 2;
/// Same for a shorter shot, in fraction of its length: a face may be found a little late.
const LEAST_SHARE: f64 = 0.8;

/// The height of a half in the export, in fraction of it.
const HALF_SHARE: f64 = 0.5;
/// Width of a half, compared with its height.
const HALF_RATIO: f64 = ZONE_RATIO / HALF_SHARE;
/// The least height of the zone of a half, in fraction of the image: a smaller one would be
/// blurred once enlarged.
const SMALLEST_ZONE: f64 = 0.4;
/// The least height of the zone, compared with the one of the face: the whole head is seen.
const LEAST_ROOM: f64 = 1.6;
/// What is left out on each side of the face of someone who must not be seen, in fraction of its
/// width: the head is wider than the face.
const HEAD_MARGIN: f64 = 0.25;
/// The furthest the middle of the face can be from a side of the zone, in fraction of its width.
/// A face a little off centre leaves room for a larger zone next to someone else.
const FURTHEST_SIDE: f64 = 0.6;
/// Where the middle of the face stands in the height of a half, from its top. There is some room
/// for the hair, and the subtitles cover neither face.
const FACE_LEVEL: f64 = 0.45;

/// The part of the image that a half shows during a passage. It moves, but keeps its size. The
/// two halves do not always have the same height.
#[derive(Debug, Clone)]
pub(super) struct Half {
    /// The height it takes in the export, in fraction of it.
    pub share: f64,
    /// In fraction of the height of the image.
    pub height: f64,
    /// The top left corner of the zone in each image, in fractions of the image.
    pub corners: Vec<(f64, f64)>,
}

impl Half {
    /// In fraction of the width of the image, whose ratio is given.
    pub(super) fn width(&self, ratio: f64) -> f64 {
        self.height * self.ratio() / ratio
    }

    /// Its width compared with its height.
    pub(super) fn ratio(&self) -> f64 {
        Self::ratio_of(self.share)
    }

    pub(super) fn ratio_of(share: f64) -> f64 {
        ZONE_RATIO / share
    }
}

/// Images in a row that show the same two people, one above the other.
pub(super) struct SplitPassage {
    pub images: Range<usize>,
    pub shown: ShownPair,
}

/// Two people of a shot, one above the other.
#[derive(Debug, Clone, Copy)]
pub(super) struct ShownPair {
    /// Its place in the list of pairs.
    pair: usize,
    /// The top one, then the bottom one.
    people: Pair,
}

impl ShownPair {
    /// What the top half shows during these images of the shot, then the bottom one.
    pub(super) fn halves(
        &self,
        people: &[Person],
        pairs: &[Duo],
        ratio: f64,
        images: Range<usize>,
    ) -> [Half; 2] {
        let scene = Scene { people, ratio };
        let pair = &pairs[self.pair];
        self.people
            .map(|person| scene.half(pair, person, images.clone()))
    }
}

/// The top person, then the bottom one: their places in the list of people.
type Pair = [usize; 2];

/// Returns the people of a shot who are in the image together, two by two.
pub(super) fn find_pairs(people: &[Person], ratio: f64, images: usize) -> Vec<Duo> {
    let scene = Scene { people, ratio };
    let mut pairs = Vec::new();
    for a in 0..people.len() {
        for b in a + 1..people.len() {
            pairs.extend(scene.pair(a, b, images));
        }
    }
    pairs
}

/// Returns the passages of a shot in split screen, in order. Between them, there is always
/// enough time for another framing. `activities` holds the one of each person in each image.
pub(super) fn find_passages(
    people: &[Person],
    pairs: &[Duo],
    activities: &[Vec<f64>],
    ratio: f64,
) -> Vec<SplitPassage> {
    if pairs.is_empty() {
        return Vec::new();
    }
    let scene = Scene { people, ratio };
    let mut shown = scene.choose_pairs(pairs, activities);
    fill_gaps(&mut shown, pairs);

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
        passages.push(SplitPassage {
            images: passage,
            shown: ShownPair {
                pair: index,
                people,
            },
        });
    }
    passages
}

/// Returns what the two halves show during all these images, even if the two people are not
/// always there or can hardly be separated: this is a choice of the user. They are the most
/// active of those who can be separated in one of these images at least. Returns `None` when
/// there is nobody like that.
pub(super) fn force(
    people: &[Person],
    pairs: &[Duo],
    activities: &[Vec<f64>],
    ratio: f64,
    images: Range<usize>,
) -> Option<[Half; 2]> {
    let candidates = pairs.iter().filter_map(|pair| {
        let together = common(people, pair.people);
        let usable: Vec<usize> = images
            .clone()
            .filter(|image| together.contains(image) && pair.zones[*image].is_some())
            .collect();
        let activity = |image: &usize| pair.activity(activities, *image);
        let total: f64 = usable.iter().map(activity).sum();
        (!usable.is_empty()).then_some((pair, total))
    });
    let (pair, _) = candidates.max_by(|(_, a), (_, b)| a.total_cmp(b))?;
    let scene = Scene { people, ratio };
    Some(
        pair.people
            .map(|person| scene.half(pair, person, images.clone())),
    )
}

/// Two people of a shot who are in the image together for some time. The first one is on the left.
pub(super) struct Duo {
    people: Pair,
    /// For each person, those who must not be seen in the same half.
    excluded: [Vec<usize>; 2],
    /// The largest height of the zone of each person in each image. `None` when their zones
    /// would be too small.
    zones: Vec<Option<[f64; 2]>>,
}

impl Duo {
    /// `activities` holds the one of each person of the shot in each image.
    fn activity(&self, activities: &[Vec<f64>], image: usize) -> f64 {
        let activities = self.people.map(|person| activities[person][image]);
        activities.iter().sum()
    }
}

struct Scene<'a> {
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

impl Scene<'_> {
    /// Returns the pair shown in each image, if any. The two people who are the most active are
    /// chosen for as long as they are there. Others only take their place in the rest of the
    /// shot.
    fn choose_pairs(&self, pairs: &[Duo], activities: &[Vec<f64>]) -> Vec<Option<usize>> {
        let images = activities[0].len();
        let shortest = SHORTEST_SPLIT.min((images as f64 * LEAST_SHARE).ceil() as usize);
        let mut shown: Vec<Option<usize>> = vec![None; images];
        let mut free = vec![true; images];
        loop {
            let candidates = pairs.iter().enumerate().filter_map(|(index, pair)| {
                let together = common(self.people, pair.people);
                let usable = |image: usize| {
                    together.contains(&image) && free[image] && pair.zones[image].is_some()
                };
                let passages: Vec<Range<usize>> = runs(images, usable)
                    .map(|run| self.steady_part(pair, run))
                    .filter(|run| run.len() >= shortest)
                    .collect();
                let activity = |image: usize| pair.activity(activities, image);
                let total: f64 = passages.iter().cloned().flatten().map(activity).sum();
                (!passages.is_empty()).then_some((index, passages, total))
            });
            let best = candidates.max_by(|(_, _, a), (_, _, b)| a.total_cmp(b));
            let Some((index, passages, _)) = best else {
                return shown;
            };
            for image in passages.into_iter().flatten() {
                shown[image] = Some(index);
            }
            // When these two are too close to be separated, nobody takes their place.
            free[common(self.people, pairs[index].people)].fill(false);
        }
    }

    /// The longest part of a passage where zones that keep their size suit the faces all along:
    /// the camera may come much closer.
    fn steady_part(&self, pair: &Duo, passage: Range<usize>) -> Range<usize> {
        let mut parts: Vec<Range<usize>> = Vec::new();
        // The smallest zone and the least one that the faces need, for each half.
        let mut sizes = [(1.0_f64, 0.0_f64); 2];
        for image in passage.clone() {
            let zones = pair.zones[image].expect("they can be separated");
            let current = [0, 1].map(|side| {
                let needed = LEAST_ROOM * self.place(pair.people[side], image).height;
                (zones[side], needed)
            });
            let next = [0, 1].map(|side| {
                let (zone, needed) = current[side];
                (sizes[side].0.min(zone), sizes[side].1.max(needed))
            });
            match parts.last_mut() {
                Some(part) if next.iter().all(|(zone, needed)| zone >= needed) => {
                    part.end = image + 1;
                    sizes = next;
                }
                _ => {
                    parts.push(image..image + 1);
                    sizes = current;
                }
            }
        }
        let longest = parts.into_iter().max_by_key(ExactSizeIterator::len);
        longest.unwrap_or(passage)
    }

    /// Returns `None` when the two people are never in the image together.
    fn pair(&self, a: usize, b: usize, images: usize) -> Option<Duo> {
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
        let mut pair = Duo {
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
    /// `margin` is left out around the others, in fraction of their faces.
    fn limits(&self, pair: &Duo, side: usize, image: usize, margin: f64) -> (f64, f64) {
        let centre = self.place(pair.people[side], image).centre;
        let (mut left, mut right) = (0.0_f64, self.ratio);
        for other in &pair.excluded[side] {
            // Someone else who is not there cannot be seen.
            if !pair.people.contains(other) && !self.people[*other].presence().contains(&image) {
                continue;
            }
            let other = self.place(*other, image);
            let half_width = other.width * (0.5 + margin);
            if other.centre < centre {
                left = left.max(other.centre + half_width);
            } else {
                right = right.min(other.centre - half_width);
            }
        }
        (left, right)
    }

    /// The height of the largest zone around this person, which stops at the edges of the
    /// image. `None` when it would be too small.
    fn largest_zone(&self, pair: &Duo, side: usize, image: usize) -> Option<f64> {
        let place = self.place(pair.people[side], image);
        let (left, right) = self.limits(pair, side, image, HEAD_MARGIN);
        let mut width = self.ratio.min(HALF_RATIO);
        if right < self.ratio {
            width = width.min(right.min((right - place.centre) / (1.0 - FURTHEST_SIDE)));
        }
        if left > 0.0 {
            width =
                width.min((self.ratio - left).min((place.centre - left) / (1.0 - FURTHEST_SIDE)));
        }
        let height = width / HALF_RATIO;
        (height >= SMALLEST_ZONE.max(LEAST_ROOM * place.height)).then_some(height)
    }

    /// What the half of this person shows during a passage of the pair.
    fn half(&self, pair: &Duo, person: usize, passage: Range<usize>) -> Half {
        let side = usize::from(pair.people[1] == person);
        let height = passage
            .clone()
            .filter_map(|image| pair.zones[image])
            .map(|zones| zones[side])
            .fold(1.0, f64::min);
        let width = height * HALF_RATIO;
        let place = |image: usize| self.place(person, image);
        let within = |left: f64, (first, last): (f64, f64)| {
            left.min(last - width)
                .max(first)
                .clamp(0.0, self.ratio - width)
        };
        let lefts: Vec<f64> = passage
            .clone()
            .map(|image| {
                let limits = self.limits(pair, side, image, HEAD_MARGIN);
                within(place(image).centre - width / 2.0, limits)
            })
            .collect();
        let middles: Vec<f64> = passage.clone().map(|image| place(image).middle).collect();
        let moves = smooth_movement(&lefts)
            .into_iter()
            .zip(smooth_movement(&middles));
        let corners = moves
            .zip(passage)
            .map(|((left, middle), image)| {
                // The smoothed zone may be a little late: no other face is seen even then.
                let left = within(left, self.limits(pair, side, image, 0.0));
                let top = (middle - height * FACE_LEVEL).clamp(0.0, 1.0 - height);
                (left / self.ratio, top)
            })
            .collect();
        Half {
            share: HALF_SHARE,
            height,
            corners,
        }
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
fn fill_gaps(shown: &mut [Option<usize>], pairs: &[Duo]) {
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
