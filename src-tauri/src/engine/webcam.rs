//! Finds the webcam of a player, inset in the image of the game. Its sides stay at the same
//! place while the game moves around them. An editor may also zoom in on the whole image for a
//! moment: the webcam is followed.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::faces::{BYTES_PER_PIXEL, Face, Image};

/// The size of the images where the sides are searched.
const WIDTH: usize = 480;
const HEIGHT: usize = 270;
/// Only one image out of this number is looked at.
pub(super) const STEP: usize = 3;

/// The least difference between the two sides of an edge, in levels of grey.
const LEAST_CONTRAST: u8 = 12;
/// An edge can be a little blurred, or drawn by hand: its sides are compared at this distance.
const REACH: usize = 2;
/// The sides are searched in this number of images in a row, in the ones of the export.
const WINDOW: usize = 60;
/// How often an edge is seen at the same place in a window. In a game, it comes and goes.
const LEAST_PERSISTENCE: f64 = 0.75;
/// The least part of a side that is seen as an edge.
const LEAST_COVERAGE: f64 = 0.6;
/// Same in a single image, where the game may have the brightness of the webcam somewhere.
const LEAST_SIDE: f64 = 0.4;
/// The most of it beyond the corners, compared with the side: the lines of a scenery go on.
const MOST_BEYOND: f64 = 0.5;
/// How many lines are compared for each side.
const CANDIDATES: usize = 14;
/// A side that is closer to the one of the image is taken as this one.
const TOUCHING: usize = 3;
/// The thickest frame drawn around a webcam: it is left out.
const THICKEST_FRAME: usize = 10;

/// A larger face, in fraction of the height of the image, is not the one of a webcam.
const LARGEST_FACE: f64 = 0.4;
/// Two faces of a window that are not further apart, in fraction of the image, are the same one.
const SAME_FACE: f64 = 0.05;
/// The least share of the images of a window where the face is seen.
const LEAST_PRESENCE: f64 = 0.3;
/// The least width and height of a webcam compared with those of the face.
const LEAST_ROOM: (f64, f64) = (1.5, 1.3);
/// The largest part of the image that a webcam takes, on each side.
const LARGEST: f64 = 0.6;
/// Its width compared with its height.
const RATIOS: Range<f64> = 0.5..2.6;

/// Two webcams whose sides are not further apart, in pixels, are at the same place.
const SAME_PLACE: usize = 9;
/// How much larger or smaller a zoom makes the webcam.
const ZOOMS: Range<f64> = 0.7..1.9;
const ZOOM_STEP: f64 = 0.01;
/// How far a zoom moves the top left corner of the webcam, in pixels.
const LONGEST_MOVE: isize = 24;
/// The longest time without seeing the sides of a webcam that is still there, in images: a blur
/// or a flash hides them.
const LONGEST_ABSENCE: usize = 30;

/// A part of the image, in fractions of its size from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Rectangle {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl From<[f64; 4]> for Rectangle {
    fn from([left, top, width, height]: [f64; 4]) -> Self {
        Self {
            left,
            top,
            width,
            height,
        }
    }
}

impl Rectangle {
    pub(super) fn contains(&self, x: f64, y: f64) -> bool {
        (self.left..self.left + self.width).contains(&x)
            && (self.top..self.top + self.height).contains(&y)
    }

    /// Whether they are at the same place, whatever the precision of the search is.
    pub(super) fn is_close_to(&self, other: &Self) -> bool {
        const TOLERANCE: f64 = 0.02;
        (self.left - other.left).abs() < TOLERANCE
            && (self.top - other.top).abs() < TOLERANCE
            && (self.width - other.width).abs() < TOLERANCE
            && (self.height - other.height).abs() < TOLERANCE
    }

    fn from_sides([left, right, top, bottom]: [f64; 4]) -> Self {
        let (width, height) = (WIDTH as f64, HEIGHT as f64);
        Self {
            left: left / width,
            top: top / height,
            width: (right - left) / width,
            height: (bottom - top) / height,
        }
    }
}

/// The left, right, top and bottom sides of a webcam, in pixels.
type Sides = [usize; 4];

/// The edges of an image: between the pixels before each column and those after it, then between
/// those above each row and below it.
pub(super) struct Edges {
    /// Column by column.
    vertical: Bits,
    /// Row by row.
    horizontal: Bits,
}

struct Bits(Vec<u64>);

impl Bits {
    fn collect(values: impl Iterator<Item = bool>) -> Self {
        let mut words = Vec::new();
        for (index, value) in values.enumerate() {
            if index % 64 == 0 {
                words.push(0);
            }
            *words.last_mut().expect("just added") |= u64::from(value) << (index % 64);
        }
        Self(words)
    }

    fn get(&self, index: usize) -> bool {
        self.0[index / 64] >> (index % 64) & 1 == 1
    }
}

impl Edges {
    pub(super) fn new(image: &Image) -> Self {
        let grey = shrink(image);
        let is_edge = |a: usize, b: usize| grey[a].abs_diff(grey[b]) >= LEAST_CONTRAST;
        let vertical = (0..=WIDTH).flat_map(|x| {
            (0..HEIGHT).map(move |y| {
                let row = y * WIDTH;
                has_sides(x, WIDTH) && is_edge(row + x - REACH, row + x + REACH - 1)
            })
        });
        let horizontal = (0..=HEIGHT).flat_map(|y| {
            (0..WIDTH).map(move |x| {
                has_sides(y, HEIGHT)
                    && is_edge((y - REACH) * WIDTH + x, (y + REACH - 1) * WIDTH + x)
            })
        });
        Self {
            vertical: Bits::collect(vertical),
            horizontal: Bits::collect(horizontal),
        }
    }
}

fn has_sides(place: usize, count: usize) -> bool {
    (REACH..=count - REACH).contains(&place)
}

/// Returns the brightness of the image in the size of the search.
fn shrink(image: &Image) -> Vec<u8> {
    let part = |index: usize, count: usize, size: usize| {
        let start = index * size / count;
        start..((index + 1) * size / count).max(start + 1)
    };
    let mut grey = Vec::with_capacity(WIDTH * HEIGHT);
    for y in 0..HEIGHT {
        let rows = part(y, HEIGHT, image.height);
        for x in 0..WIDTH {
            let columns = part(x, WIDTH, image.width);
            let count = 4 * rows.len() * columns.len();
            let mut total = 0;
            for row in rows.clone() {
                let start = row * image.width;
                let pixels = &image.pixels[(start + columns.start) * BYTES_PER_PIXEL
                    ..(start + columns.end) * BYTES_PER_PIXEL];
                for pixel in pixels.as_chunks::<BYTES_PER_PIXEL>().0 {
                    // Blue, green and red. The eye sees green best.
                    let [blue, green, red, _] = pixel.map(usize::from);
                    total += blue + 2 * green + red;
                }
            }
            grey.push((total / count) as u8);
        }
    }
    grey
}

/// The edges that are at the same place in several images. They are counted from the beginning
/// of each line, to know at once how many there are in a part of it.
struct Lines {
    vertical: Vec<Vec<u32>>,
    horizontal: Vec<Vec<u32>>,
}

impl Lines {
    fn new(images: &[Edges]) -> Self {
        let least = (images.len() as f64 * LEAST_PERSISTENCE).ceil() as usize;
        let count = |bits: fn(&Edges) -> &Bits, length: usize, lines: usize| {
            let line = |place: usize| {
                let mut total = 0;
                let mut sums = Vec::with_capacity(length + 1);
                sums.push(0);
                for along in place * length..(place + 1) * length {
                    let seen = images.iter().filter(|image| bits(image).get(along));
                    total += u32::from(seen.count() >= least);
                    sums.push(total);
                }
                sums
            };
            (0..=lines).map(line).collect()
        };
        Self {
            vertical: count(|edges| &edges.vertical, HEIGHT, WIDTH),
            horizontal: count(|edges| &edges.horizontal, WIDTH, HEIGHT),
        }
    }

    /// Searches the webcam that shows this face. Returns how well it was found too. `ratio` is
    /// the width of the image compared with its height.
    fn find(&self, face: &Face, ratio: f64) -> Option<(f64, Sides)> {
        let pixels = |fraction: f64, size: usize| (fraction.clamp(0.0, 1.0) * size as f64) as usize;
        let across = pixels(face.left, WIDTH)..pixels(face.left + face.width, WIDTH);
        let down = pixels(face.top, HEIGHT)..pixels(face.top + face.height, HEIGHT);
        if across.is_empty() || down.is_empty() {
            return None;
        }
        let vertical = |places| candidates(&self.vertical, places, &down, WIDTH);
        let horizontal = |places| candidates(&self.horizontal, places, &across, HEIGHT);
        let lefts = vertical(0..across.start + 1);
        let rights = vertical(across.end..WIDTH + 1);
        let tops = horizontal(0..down.start + 1);
        let bottoms = horizontal(down.end..HEIGHT + 1);

        let widths = across.len() as f64 * LEAST_ROOM.0..=LARGEST * WIDTH as f64;
        let heights = down.len() as f64 * LEAST_ROOM.1..=LARGEST * HEIGHT as f64;
        let mut best: Option<(f64, Sides)> = None;
        for &left in &lefts {
            for right in rights.iter().copied() {
                let width = (right - left) as f64;
                if !widths.contains(&width) {
                    continue;
                }
                for &top in &tops {
                    for &bottom in &bottoms {
                        let height = (bottom - top) as f64;
                        let shape = width / WIDTH as f64 * ratio / (height / HEIGHT as f64);
                        if !heights.contains(&height) || !RATIOS.contains(&shape) {
                            continue;
                        }
                        let sides = [left, right, top, bottom];
                        if let Some(score) = self.score(sides)
                            && best.is_none_or(|(best, _)| score > best)
                        {
                            best = Some((score, sides));
                        }
                    }
                }
            }
        }
        best.map(|(score, sides)| (score, self.without_frame(sides)))
    }

    /// The sides that are inside the image, with the line of each one and what it covers.
    fn inner_sides(&self, sides: Sides) -> impl Iterator<Item = (bool, &[u32], Range<usize>)> {
        let [left, right, top, bottom] = sides;
        let vertical = [(left, left == 0), (right, right == WIDTH)]
            .map(|(place, border)| (true, &self.vertical[place], border, top..bottom));
        let horizontal = [(top, top == 0), (bottom, bottom == HEIGHT)]
            .map(|(place, border)| (false, &self.horizontal[place], border, left..right));
        let sides = vertical.into_iter().chain(horizontal);
        sides
            .filter(|(_, _, border, _)| !border)
            .map(|(vertical, line, _, along)| (vertical, &line[..], along))
    }

    /// How well these sides surround a webcam. `None` when they do not.
    fn score(&self, sides: Sides) -> Option<f64> {
        let mut score = 0.0;
        let mut directions = [false; 2];
        for (vertical, line, along) in self.inner_sides(sides) {
            let covered = coverage(line, &along);
            if covered < LEAST_COVERAGE {
                return None;
            }
            let length = along.len() / 2;
            let before = along.start.saturating_sub(length)..along.start.saturating_sub(REACH);
            let after = along.end + REACH..along.end + length;
            if [before, after]
                .iter()
                .any(|beyond| coverage(line, beyond) > MOST_BEYOND * covered)
            {
                return None;
            }
            directions[usize::from(vertical)] = true;
            // The largest one wins: there are other lines inside the webcam.
            score += (covered - LEAST_COVERAGE / 2.0) * along.len() as f64;
        }
        // Otherwise this is only a band of the image, such as a wall.
        (directions == [true; 2]).then_some(score)
    }

    /// Moves the sides to the inside of the frame drawn around the webcam, if any.
    fn without_frame(&self, [left, right, top, bottom]: Sides) -> Sides {
        let (across, down) = (left..right, top..bottom);
        let vertical = |place: &usize| coverage(&self.vertical[*place], &down) >= LEAST_COVERAGE;
        let horizontal =
            |place: &usize| coverage(&self.horizontal[*place], &across) >= LEAST_COVERAGE;
        // A webcam is larger than two frames.
        let after = |side: usize| side + 1..side + THICKEST_FRAME;
        let before = |side: usize| side - THICKEST_FRAME..side;
        [
            after(left).rfind(vertical).unwrap_or(left),
            before(right).find(vertical).unwrap_or(right),
            after(top).rfind(horizontal).unwrap_or(top),
            before(bottom).find(horizontal).unwrap_or(bottom),
        ]
    }

    /// The share of these sides that is an edge, on average and without those of the image. It
    /// is zero when one of them is missing.
    fn resemblance(&self, sides: Sides) -> f64 {
        let [mut covered, mut count] = [0.0; 2];
        for (_, line, along) in self.inner_sides(sides) {
            let side = coverage(line, &along);
            if side < LEAST_SIDE {
                return 0.0;
            }
            covered += side;
            count += 1.0;
        }
        if count == 0.0 { 0.0 } else { covered / count }
    }

    /// Where this webcam is in an image that was zoomed. `None` when it is not seen.
    fn find_zoomed(&self, sides: Sides) -> Option<[f64; 4]> {
        let mut best: Option<(f64, [f64; 4])> = None;
        let [left, right, top, bottom] = sides.map(|side| side as f64);
        let zooms = ((ZOOMS.end - ZOOMS.start) / ZOOM_STEP) as usize;
        for zoom in (0..=zooms).map(|step| ZOOMS.start + step as f64 * ZOOM_STEP) {
            let (width, height) = ((right - left) * zoom, (bottom - top) * zoom);
            for x in -LONGEST_MOVE..=LONGEST_MOVE {
                let left = left + x as f64;
                if left < 0.0 || left + width > WIDTH as f64 {
                    continue;
                }
                for y in -LONGEST_MOVE..=LONGEST_MOVE {
                    let top = top + y as f64;
                    if top < 0.0 || top + height > HEIGHT as f64 {
                        continue;
                    }
                    let zoomed = [left, left + width, top, top + height];
                    let found = self.resemblance(zoomed.map(|side| side.round() as usize));
                    if found >= LEAST_COVERAGE && best.is_none_or(|(best, _)| found > best) {
                        best = Some((found, zoomed));
                    }
                }
            }
        }
        best.map(|(_, sides)| sides)
    }
}

/// The share of this part of a line that is an edge.
fn coverage(line: &[u32], part: &Range<usize>) -> f64 {
    let last = line.len() - 1;
    let (start, end) = (part.start.min(last), part.end.min(last));
    if start >= end {
        return 0.0;
    }
    f64::from(line[end] - line[start]) / (end - start) as f64
}

/// The lines that can be a side among these places, next to the face, which takes `along`. The
/// side of the image is one of them.
fn candidates(
    lines: &[Vec<u32>],
    places: Range<usize>,
    along: &Range<usize>,
    size: usize,
) -> Vec<usize> {
    let border = if places.start == 0 { 0 } else { size };
    let mut found: Vec<(f64, usize)> = places
        .filter(|place| place.abs_diff(border) > TOUCHING)
        .map(|place| (coverage(&lines[place], along), place))
        .filter(|(coverage, _)| *coverage >= LEAST_COVERAGE)
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(CANDIDATES);
    let found = found.into_iter().map(|(_, place)| place);
    found.chain([border]).collect()
}

/// Returns where the webcam is in each image of a clip, if there is one. `faces` holds those of
/// each image, `edges` the ones of an image out of [`STEP`], and `cuts` the images that begin a
/// shot. `ratio` is the width of the image compared with its height.
pub(super) fn track(
    edges: &[Edges],
    faces: &[Vec<Face>],
    cuts: &[usize],
    ratio: f64,
) -> Vec<Option<Rectangle>> {
    let mut webcams = vec![None; faces.len()];
    let limits: Vec<usize> = [0]
        .iter()
        .chain(cuts)
        .copied()
        .chain([faces.len()])
        .collect();
    let shots = limits.windows(2).map(|limits| limits[0]..limits[1]);
    let places = find_places(edges, faces, shots.clone(), ratio);
    if places.is_empty() {
        return webcams;
    }
    for shot in shots {
        let seen: Vec<(usize, [f64; 4])> = looked_at(&shot)
            .filter_map(|index| {
                let sides = locate(&edges[index..=index], &places)?;
                Some((index * STEP, sides))
            })
            .collect();
        fill(&mut webcams[shot.clone()], shot.start, &seen);
        if !shows_player(&webcams[shot.clone()], &faces[shot.clone()]) {
            webcams[shot].fill(None);
            continue;
        }
        // A very short shot may only hold a blur.
        if seen.is_empty() && shot.len() <= LONGEST_ABSENCE && shot.start > 0 {
            let previous = webcams[shot.start - 1];
            webcams[shot].fill(previous);
        }
    }
    webcams
}

/// Whether the faces of a shot are rather in the webcam than elsewhere. When the player fills the
/// image, what is behind may have the sides of the webcam.
fn shows_player(webcams: &[Option<Rectangle>], faces: &[Vec<Face>]) -> bool {
    let [mut inside, mut outside] = [0, 0];
    for (webcam, faces) in webcams.iter().zip(faces) {
        let Some(webcam) = webcam else { continue };
        let is_inside = |face: &Face| {
            webcam.contains(face.left + face.width / 2.0, face.top + face.height / 2.0)
        };
        if faces.iter().any(is_inside) {
            inside += 1;
        } else if !faces.is_empty() {
            outside += 1;
        }
    }
    inside >= outside
}

/// Which of the edges are the ones of these images.
fn looked_at(images: &Range<usize>) -> Range<usize> {
    images.start.div_ceil(STEP)..images.end.div_ceil(STEP)
}

/// Returns where a webcam stays, from the most frequent place to the least.
fn find_places(
    edges: &[Edges],
    faces: &[Vec<Face>],
    shots: impl Iterator<Item = Range<usize>>,
    ratio: f64,
) -> Vec<Sides> {
    let mut groups: Vec<Vec<Sides>> = Vec::new();
    for shot in shots {
        for start in shot.clone().step_by(WINDOW) {
            let window = start..(start + WINDOW).min(shot.end);
            let faces = steady_faces(&faces[window.clone()]);
            let looked_at = looked_at(&window);
            if faces.is_empty() || looked_at.is_empty() {
                continue;
            }
            let lines = Lines::new(&edges[looked_at]);
            let found = faces.iter().filter_map(|face| lines.find(face, ratio));
            let Some((_, sides)) = found.max_by(|(a, _), (b, _)| a.total_cmp(b)) else {
                continue;
            };
            let same = |group: &&mut Vec<Sides>| {
                let mut pairs = group[0].iter().zip(&sides);
                pairs.all(|(a, b)| a.abs_diff(*b) <= SAME_PLACE)
            };
            match groups.iter_mut().find(same) {
                Some(group) => group.push(sides),
                None => groups.push(vec![sides]),
            }
        }
    }
    groups.sort_by_key(|group| std::cmp::Reverse(group.len()));
    let median = |group: &Vec<Sides>| {
        [0, 1, 2, 3].map(|side| {
            let mut places: Vec<usize> = group.iter().map(|sides| sides[side]).collect();
            places.sort_unstable();
            places[places.len() / 2]
        })
    };
    groups.iter().map(median).collect()
}

/// The small faces that stay at the same place in these images.
fn steady_faces(images: &[Vec<Face>]) -> Vec<Face> {
    let mut groups: Vec<Vec<Face>> = Vec::new();
    for face in images.iter().flatten() {
        if face.height > LARGEST_FACE {
            continue;
        }
        let same = |group: &&mut Vec<Face>| {
            let other = &group[0];
            let across = face.left + face.width / 2.0 - other.left - other.width / 2.0;
            let down = face.top + face.height / 2.0 - other.top - other.height / 2.0;
            across.hypot(down) <= SAME_FACE
        };
        match groups.iter_mut().find(same) {
            Some(group) => group.push(*face),
            None => groups.push(vec![*face]),
        }
    }
    groups.retain(|group| group.len() as f64 >= images.len() as f64 * LEAST_PRESENCE);
    groups.iter().map(|group| median_face(group)).collect()
}

/// `faces` cannot be empty.
pub(super) fn median_face(faces: &[Face]) -> Face {
    let median = |value: fn(&Face) -> f64| {
        let mut values: Vec<f64> = faces.iter().map(value).collect();
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    };
    Face {
        left: median(|face| face.left),
        top: median(|face| face.top),
        width: median(|face| face.width),
        height: median(|face| face.height),
        mouth: None,
    }
}

/// Searches the webcam in a single image: at one of its places, or else where a zoom has put it.
fn locate(image: &[Edges], places: &[Sides]) -> Option<[f64; 4]> {
    let lines = Lines::new(image);
    let still = places.iter().find(|sides| {
        // The webcam does not tremble: a place that suits is preferred to a zoom.
        lines.resemblance(**sides) >= LEAST_COVERAGE
    });
    if let Some(sides) = still {
        return Some(sides.map(|side| side as f64));
    }
    lines.find_zoomed(places[0])
}

/// Completes the images of a shot, whose first one is `start`, from those where the webcam was
/// seen. They are at least one image apart, in order.
fn fill(webcams: &mut [Option<Rectangle>], start: usize, seen: &[(usize, [f64; 4])]) {
    let end = start + webcams.len();
    let (Some(&(first, before)), Some(&(last, after))) = (seen.first(), seen.last()) else {
        return;
    };
    if first - start <= LONGEST_ABSENCE {
        webcams[..first - start].fill(Some(Rectangle::from_sides(before)));
    }
    if end - last <= LONGEST_ABSENCE {
        webcams[last - start..].fill(Some(Rectangle::from_sides(after)));
    }
    for pair in seen.windows(2) {
        let [(from, before), (to, after)] = [pair[0], pair[1]];
        for image in from..to {
            let progress = (image - from) as f64 / (to - from) as f64;
            let sides =
                [0, 1, 2, 3].map(|side| before[side] + (after[side] - before[side]) * progress);
            if to - from <= LONGEST_ABSENCE || image == from {
                webcams[image - start] = Some(Rectangle::from_sides(sides));
            }
        }
    }
    webcams[last - start] = Some(Rectangle::from_sides(after));
}
