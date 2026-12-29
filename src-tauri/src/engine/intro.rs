//! The beginning of a clip: the whole image over a blurred background, under a label that
//! shows the title.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::color::Color;
use super::fonts::{self, Font};
use super::generation::{self, FRAME_RATE, HEIGHT, WIDTH};
use super::source::Source;
use super::subtitles;

/// Whether the clips begin with their title, and how it looks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct IntroSettings {
    pub enabled: bool,
    /// How long it lasts. A shorter clip only has the intro.
    pub seconds: u32,
    /// The identifier of the font.
    pub font: String,
    /// Of the label, behind the title.
    pub color: Color,
}

impl Default for IntroSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            seconds: 3,
            font: fonts::DEFAULT.to_owned(),
            color: Color::new(0xff, 0x4f, 0xe5),
        }
    }
}

/// The sizes to try for the title, in pixels, each with the most lines it can take. Two lines
/// are read faster than three larger ones.
const ATTEMPTS: [(f64, usize); 7] = [
    (88.0, 2),
    (78.0, 2),
    (70.0, 2),
    (78.0, 3),
    (66.0, 3),
    (56.0, 3),
    (48.0, 4),
];
/// Leaves room for the label, its border and its slope.
const MAX_LINE_WIDTH: f64 = 860.0;
/// Of the label around its text, compared with the size of the font.
const PADDING_SIDE: f64 = 0.5;
const LABEL_LINE_HEIGHT: f64 = 1.5;
/// From a line to the next one: the labels overlap.
const LINE_PITCH: f64 = 1.2;
const CORNER: f64 = 0.36;
const BORDER: u32 = 10;
/// In degrees. The right side is higher.
const SLOPE: f64 = 2.5;
/// Between the label and the image.
const GAP: f64 = 70.0;
/// The applications draw their own buttons above.
const MIN_TOP: f64 = 200.0;
/// Between the subtitles and the bottom of the image.
const SUBTITLE_MARGIN: u32 = 20;

const NO_BREAK_SPACE: char = '\u{a0}';

/// The intro of a clip, whose files are written.
pub(super) struct Intro {
    /// Draws the intro over the framed clip.
    images: u32,
    drawing: String,
    subtitles_bottom: u32,
}

impl Intro {
    /// Writes the files of the intro in `dir`. The clip has `frames` images.
    pub(super) fn new(
        settings: &IntroSettings,
        font: &Font,
        source: &Source,
        title: &str,
        frames: u32,
        dir: &Path,
    ) -> io::Result<Self> {
        // As wide as the export. A vertical source fills it.
        let height = 2 * (f64::from(WIDTH) / source.ratio() / 2.0).round() as u32;
        let height = height.clamp(2, HEIGHT);
        let top = (HEIGHT - height) / 2;
        let ass = dir.join("intro.ass");
        let fonts_dir = dir.join("intro-fonts");
        font.install(&fonts_dir)?;
        fs::write(&ass, document(title, font, settings.color, f64::from(top)))?;
        let label = fonts::ass_filter(&ass, &fonts_dir);
        let drawing = if height == HEIGHT {
            format!("{},{label}", generation::fixed_crop(0.5))
        } else {
            // Blurred when it is small, which is much faster, then darkened a little.
            format!(
                "split[introa][introb];\
                 [introa]{},scale=270:480:out_range=tv,setsar=1,format=yuv420p,gblur=sigma=12,\
                 lutyuv=y='16+(val-16)*0.7',scale={WIDTH}:{HEIGHT}[introback];\
                 [introb]scale={WIDTH}:{height}:out_range=tv,setsar=1,format=yuv420p[introfront];\
                 [introback][introfront]overlay=0:{top},{label}",
                generation::largest_zone(0.5)
            )
        };
        Ok(Self {
            images: (settings.seconds.max(1).saturating_mul(FRAME_RATE)).min(frames),
            drawing,
            subtitles_bottom: top + height - SUBTITLE_MARGIN,
        })
    }

    /// Shows the intro, then the image drawn by `framing`.
    pub(super) fn filter(&self, framing: &str) -> String {
        format!(
            "split[introin][clipin];[clipin]{framing}[framed];\
             [introin]trim=end_frame={},{}[intro];\
             [framed][intro]overlay=eof_action=pass,format=yuv420p",
            self.images, self.drawing
        )
    }

    pub(super) fn images(&self) -> usize {
        self.images as usize
    }

    /// Where the subtitles stand during the intro: the bottom of the text, in pixels from
    /// the top.
    pub(super) fn subtitles_bottom(&self) -> u32 {
        self.subtitles_bottom
    }
}

/// `image_top` is the one of the image under the label.
fn document(title: &str, font: &Font, color: Color, image_top: f64) -> String {
    let (size, lines) = lay_out(title, font);
    // Only characters that are not drawn: there is no label either.
    if lines.is_empty() {
        return "[Script Info]\nScriptType: v4.00+\n\n[Events]\n".to_owned();
    }
    let pitch = size * LINE_PITCH;
    let line_height = size * LABEL_LINE_HEIGHT;
    let height = pitch * (lines.len() - 1) as f64 + line_height;
    let top = (image_top - GAP - height).max(MIN_TOP);
    let middle = f64::from(WIDTH) / 2.0;
    // Everything turns around the centre of the label.
    let turn = format!("\\org({middle},{:.1})\\frz{SLOPE}", top + height / 2.0);

    let label: Vec<String> = half_widths(&lines, size, font)
        .into_iter()
        .enumerate()
        .map(|(index, half)| {
            let top = top + pitch * index as f64;
            rounded_rectangle(
                (middle - half, top),
                (middle + half, top + line_height),
                size * CORNER,
            )
        })
        .collect();
    let label = label.join(" ");

    let mut document = format!(
        "[Script Info]\n\
         ScriptType: v4.00+\n\
         PlayResX: {WIDTH}\n\
         PlayResY: {HEIGHT}\n\
         WrapStyle: 2\n\
         ScaledBorderAndShadow: yes\n\
         \n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, BackColour, \
         BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Title,{},{:.1},&H00FFFFFF,&H00FFFFFF,&H90000000,1,0,3,5,0,0,0,1\n\
         Style: Label,{},20,&H00FFFFFF,&H00FFFFFF,&H00000000,1,{BORDER},0,7,0,0,0,1\n\
         \n\
         [Events]\n\
         Format: Layer, Start, End, Style, Text\n",
        font.ass_name(),
        size * font.line_height(),
        font.ass_name(),
    );
    let mut add = |layer: u32, style: &str, text: String| {
        // Longer than any intro.
        document += &format!("Dialogue: {layer},0:00:00.00,9:00:00.00,{style},{text}\n");
    };
    let shadow = "\\1c&H000000&\\3c&H000000&\\1a&H70&\\3a&H70&\\blur10";
    add(
        0,
        "Label",
        format!("{{\\pos(0,14){turn}{shadow}\\p1}}{label}"),
    );
    add(
        1,
        "Label",
        format!("{{\\pos(0,0){turn}\\1c{}\\p1}}{label}", color.ass()),
    );
    for (index, line) in lines.iter().enumerate() {
        let centre = top + pitch * index as f64 + line_height / 2.0;
        let y = centre - size * font.capitals_offset();
        let text = subtitles::escape(line);
        add(
            2,
            "Title",
            format!("{{\\pos({middle},{y:.1}){turn}}}{text}"),
        );
    }
    document
}

/// An ASS drawing.
fn rounded_rectangle((left, top): (f64, f64), (right, bottom): (f64, f64), corner: f64) -> String {
    // How far the control points of a quarter of a circle are from its ends.
    let control = corner * 0.448;
    let point = |x: f64, y: f64| format!("{x:.0} {y:.0}");
    let quarter = |from: (f64, f64), to: (f64, f64), end: (f64, f64)| {
        let points = [from, to, end].map(|(x, y)| point(x, y));
        format!("b {}", points.join(" "))
    };
    [
        format!("m {}", point(left + corner, top)),
        format!("l {}", point(right - corner, top)),
        quarter(
            (right - control, top),
            (right, top + control),
            (right, top + corner),
        ),
        format!("l {}", point(right, bottom - corner)),
        quarter(
            (right, bottom - control),
            (right - control, bottom),
            (right - corner, bottom),
        ),
        format!("l {}", point(left + corner, bottom)),
        quarter(
            (left + control, bottom),
            (left, bottom - control),
            (left, bottom - corner),
        ),
        format!("l {}", point(left, top + corner)),
        quarter(
            (left, top + control),
            (left + control, top),
            (left + corner, top),
        ),
    ]
    .join(" ")
}

/// Chooses the size of the title, and its lines.
fn lay_out(title: &str, font: &Font) -> (f64, Vec<String>) {
    let words = words(title);
    for (size, max_lines) in ATTEMPTS {
        let lines_within = |limit: f64| {
            let fits = |line: &str| font.width(line) * size <= limit;
            let lines = wrap(&words, fits);
            lines.iter().all(|line| fits(line)).then_some(lines)
        };
        let Some(lines) = lines_within(MAX_LINE_WIDTH).filter(|lines| lines.len() <= max_lines)
        else {
            continue;
        };
        // The narrowest limit that needs no other line gives the most even ones.
        let even = (1..20).rev().map_while(|part| {
            lines_within(MAX_LINE_WIDTH * f64::from(part) / 20.0)
                .filter(|narrower| narrower.len() == lines.len())
        });
        return (size, even.last().unwrap_or(lines));
    }
    // Too long even in small: the end is left out, and so is the one of a word too wide.
    let (size, max_lines) = ATTEMPTS[ATTEMPTS.len() - 1];
    let fits = |line: &str| font.width(line) * size <= MAX_LINE_WIDTH;
    let mut lines = wrap(&words, fits);
    let shortened = lines.len() > max_lines;
    lines.truncate(max_lines);
    let last = lines.len() - 1;
    for (index, line) in lines.iter_mut().enumerate() {
        if fits(line) && !(shortened && index == last) {
            continue;
        }
        while !fits(&format!("{line}…")) {
            let end = line
                .rfind(' ')
                .or(line.char_indices().last().map(|(end, _)| end));
            line.truncate(end.unwrap_or(0));
        }
        line.push('…');
    }
    (size, lines)
}

/// Half the width of the label behind each line.
fn half_widths(lines: &[String], size: f64, font: &Font) -> Vec<f64> {
    let half = |line: &String| size * (font.width(line) / 2.0 + PADDING_SIDE);
    let mut halves: Vec<f64> = lines.iter().map(half).collect();
    // Between two lines of almost the same width, the edge would show a small notch.
    for _ in 1..lines.len() {
        for index in 1..lines.len() {
            let (above, below) = (halves[index - 1], halves[index]);
            if (above - below).abs() < size * CORNER {
                halves[index - 1] = above.max(below);
                halves[index] = above.max(below);
            }
        }
    }
    halves
}

/// Fills each line with the words that fit. A word that does not is alone on its line.
fn wrap(words: &[String], fits: impl Fn(&str) -> bool) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in words {
        if let Some(line) = lines.last_mut() {
            let longer = format!("{line} {word}");
            if fits(&longer) {
                *line = longer;
                continue;
            }
        }
        lines.push(word.clone());
    }
    lines
}

/// The words of a title. French puts a space around some marks, but
/// never a line break.
fn words(title: &str) -> Vec<String> {
    let title: String = title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut words: Vec<String> = Vec::new();
    for word in title.split([' ', '\t']).filter(|word| !word.is_empty()) {
        let closes = word.starts_with(['!', '?', ':', ';', '»', '%', '€']);
        match words.last_mut() {
            Some(previous) if closes || previous.ends_with('«') => {
                previous.push(NO_BREAK_SPACE);
                previous.push_str(word);
            }
            _ => words.push(word.to_owned()),
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    /// The size and the lines of a title in the default font.
    fn laid_out(title: &str) -> (f64, Vec<String>) {
        let dir = TempDir::new().unwrap();
        lay_out(title, &fonts::load(dir.path(), fonts::DEFAULT).unwrap())
    }

    #[test]
    fn a_short_title_is_on_one_line_in_the_largest_size() {
        assert_eq!(laid_out("Le but"), (88.0, vec!["Le but".to_owned()]));
    }

    #[test]
    fn the_lines_of_a_title_are_even() {
        let (_, lines) = laid_out("135 € d'amende pour avoir marché...");

        assert_eq!(lines, ["135\u{a0}€ d'amende", "pour avoir marché..."]);
    }

    #[test]
    fn a_long_title_is_smaller_but_complete() {
        let title =
            "Il a reçu une amende de cent trente-cinq euros simplement parce qu'il marchait";

        let (size, lines) = laid_out(title);

        assert!(size < 88.0, "{size}");
        assert!((3..=4).contains(&lines.len()), "{lines:?}");
        assert_eq!(lines.join(" "), title);
    }

    #[test]
    fn a_title_that_is_too_long_ends_between_two_words() {
        let title = "Pourquoi personne ne raconte jamais cette histoire incroyable ".repeat(5);

        let (_, lines) = laid_out(&title);

        assert_eq!(lines.len(), 4);
        let text = lines.join(" ");
        let kept = text.strip_suffix('…').unwrap();
        assert!(title.starts_with(&format!("{kept} ")), "{text}");
    }

    #[test]
    fn a_word_that_is_too_wide_is_shortened() {
        let (_, lines) = laid_out(&"é".repeat(200));

        let [line] = &lines[..] else {
            panic!("{lines:?}")
        };
        assert!(line.starts_with("éééééé") && line.ends_with("é…"), "{line}");
    }

    #[test]
    fn a_line_never_begins_with_a_mark_nor_ends_with_an_opening_quote() {
        // The length of the first word moves the place of the line break.
        for length in 1..30 {
            let title = format!("{} vraiment ? « Oui » : 100 % !", "a".repeat(length));
            for line in laid_out(&title).1 {
                assert!(!line.starts_with(['?', '»', ':', '%', '!']), "{line}");
                assert!(!line.ends_with('«'), "{line}");
            }
        }
    }
}
