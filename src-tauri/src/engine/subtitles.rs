//! Turns timed words into the ASS file that FFmpeg burns into the image.

use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ttf_parser::Face;
use unicode_normalization::UnicodeNormalization;

use super::generation::{FRAME_RATE, HEIGHT, WIDTH};
use super::media_tools;
use super::transcription::{Language, Word};

/// How the text follows the voice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SubtitleStyle {
    /// A few words appear together, when the first one is spoken.
    #[default]
    WordGroups,
    /// The same groups, where the word being spoken has another colour.
    HighlightedWord,
}

/// Whether the clips have subtitles, the language spoken in them and the style of the text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SubtitleSettings {
    pub enabled: bool,
    pub language: Language,
    pub style: SubtitleStyle,
}

/// A group is short enough to be read at a glance.
const MAX_WORDS: usize = 4;
/// A silence that separates two groups, in seconds.
const PAUSE: f64 = 0.5;
/// How long a group stays after its last word when a silence follows.
const HOLD: f64 = 0.3;
/// The longest a word is taken to last, in seconds. Whisper stretches some of them over the
/// silence that follows.
const MAX_WORD_SECONDS: f64 = 1.5;
/// The least time a group is shown, for each of its words. Whisper sometimes gives the same
/// time to several words in a row.
const MIN_SECONDS_PER_WORD: f64 = 0.15;
/// The least time a word is highlighted: three images.
const MIN_HIGHLIGHT_SECONDS: f64 = 0.1;

const FONT: &[u8] = include_bytes!("../../fonts/Montserrat-ExtraBold.ttf");
const FONT_NAME: &str = "Montserrat ExtraBold";
/// Size of the font, in pixels.
const TEXT_SIZE: f64 = 84.0;
const OUTLINE: u32 = 7;
/// The colours are written in the order of ASS: blue, green, red.
const COLOUR: &str = "&HFFFFFF&";
/// Of the word being spoken: a golden yellow.
const ACCENT_COLOUR: &str = "&H00D7FF&";
const MARGIN_SIDE: u32 = WIDTH * 8 / 100;
const MARGIN_BOTTOM: u32 = HEIGHT * 20 / 100;
const MAX_LINE_WIDTH: f64 = (WIDTH - 2 * MARGIN_SIDE) as f64;

const NO_BREAK_SPACE: char = '\u{a0}';

/// How the descriptions of sounds begin, that Whisper writes between parentheses.
const SOUNDS: [&str; 8] = [
    "musique",
    "rire",
    "applaudissement",
    "silence",
    "bruit",
    "music",
    "laugh",
    "applause",
];

/// What Whisper invents when nobody speaks: it learned from subtitles that end like this.
/// Only the letters and digits are compared.
const INVENTED_CREDITS: [&str; 5] = [
    "soustitragesociétéradiocanada",
    "soustitragest501",
    "soustitresréalisésparlacommunautédamaraorg",
    "soustitresréalisésparalacommunautédamaraorg",
    "subtitlesbytheamaraorgcommunity",
];

/// The words shown together, in seconds from the beginning of the clip.
struct Group {
    words: Vec<Word>,
    start: f64,
    end: f64,
}

/// The files that FFmpeg needs to draw the subtitles.
pub(super) struct SubtitleFiles {
    ass: PathBuf,
    fonts_dir: PathBuf,
}

impl SubtitleFiles {
    pub(super) fn filter(&self) -> String {
        format!(
            "ass=filename={}:fontsdir={}",
            media_tools::filter_value(&self.ass),
            media_tools::filter_value(&self.fonts_dir)
        )
    }
}

/// Writes the subtitles of a clip in `dir`. Returns `None` when there is nothing to show.
/// In the images `split` in two halves, the text is centred between them, away from the faces.
pub(super) fn write(
    dir: &Path,
    words: &[Word],
    duration: f64,
    style: SubtitleStyle,
    split: &[Range<usize>],
) -> io::Result<Option<SubtitleFiles>> {
    let font = Font::new();
    let groups = group(&attach_punctuation(&speech(words)), &font, duration);
    if groups.is_empty() {
        return Ok(None);
    }
    let files = SubtitleFiles {
        ass: dir.join("subtitles.ass"),
        fonts_dir: dir.join("fonts"),
    };
    fs::create_dir(&files.fonts_dir)?;
    fs::write(files.fonts_dir.join("subtitles.ttf"), FONT)?;
    fs::write(&files.ass, document(&groups, &font, style, split))?;
    Ok(Some(files))
}

/// Corrects the words that Whisper makes last too long.
pub(super) fn without_stretching(mut words: Vec<Word>) -> Vec<Word> {
    for word in &mut words {
        word.end = word.end.min(word.start + MAX_WORD_SECONDS);
    }
    words
}

/// Leaves out what was not said: the descriptions of sounds and the invented credits.
fn speech(words: &[Word]) -> Vec<Word> {
    // An accent is a single character with its letter, as in the font. A line break would
    // end the subtitle.
    let words: Vec<Word> = words
        .iter()
        .map(|word| Word {
            text: word
                .text
                .split(|c: char| c.is_control() || c == ' ')
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
                .nfc()
                .collect(),
            start: word.start,
            end: word.end,
        })
        .filter(|word| !word.text.is_empty())
        .collect();

    let mut speech = Vec::new();
    let mut index = 0;
    while index < words.len() {
        match unspoken(&words[index..]) {
            0 => {
                speech.push(words[index].clone());
                index += 1;
            }
            count => index += count,
        }
    }
    speech
}

/// How many words, from the first one, were not said.
fn unspoken(words: &[Word]) -> usize {
    let first = &words[0].text;
    for (opening, closing) in [('[', ']'), ('*', '*'), ('(', ')')] {
        let Some(rest) = first.strip_prefix(opening) else {
            continue;
        };
        let mut content = String::new();
        // The mark can be alone, so `*` is not closed by the word that opens it.
        for (index, word) in words.iter().enumerate().take(6) {
            let text = if index == 0 { rest } else { &word.text };
            content += &letters(text);
            if text.trim_end_matches(['.', ',']).ends_with(closing) {
                let described =
                    opening != '(' || SOUNDS.iter().any(|sound| content.starts_with(sound));
                return if described { index + 1 } else { 0 };
            }
        }
    }
    let mut content = String::new();
    for (index, word) in words.iter().enumerate() {
        content += &letters(&word.text);
        if INVENTED_CREDITS.contains(&&*content) {
            return index + 1;
        }
        if !INVENTED_CREDITS
            .iter()
            .any(|credits| credits.starts_with(&content))
        {
            break;
        }
    }
    0
}

fn letters(text: &str) -> String {
    let letters = text.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// Joins the marks that stand alone to the word before, or to the word after for those
/// that open something.
fn attach_punctuation(words: &[Word]) -> Vec<Word> {
    let mut attached: Vec<Word> = Vec::new();
    let mut opening = String::new();
    for word in words {
        let text = &word.text;
        if text.chars().any(char::is_alphanumeric) {
            attached.push(Word {
                text: std::mem::take(&mut opening) + text,
                ..*word
            });
        } else if text.ends_with(['«', '(', '[', '{', '“', '‘', '¿', '¡']) {
            opening += text;
            if text.ends_with('«') {
                opening.push(NO_BREAK_SPACE);
            }
        } else if let Some(previous) = attached.last_mut() {
            // French puts a space before these, but never a line break.
            if text.starts_with(['!', '?', ':', ';', '»', '%', '€', '-', '–', '—']) {
                previous.text.push(NO_BREAK_SPACE);
            }
            previous.text += text;
        }
    }
    attached
}

fn group(words: &[Word], font: &Font, duration: f64) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for word in words {
        if let Some(group) = groups.last_mut()
            && group.words.len() < MAX_WORDS
            && word.start - group.end <= PAUSE
            && !group
                .words
                .last()
                .is_some_and(|word| ends_sentence(&word.text))
        {
            group.words.push(word.clone());
            if font.lines(&group.words).is_some() {
                group.end = word.end;
                continue;
            }
            group.words.pop();
        }
        groups.push(Group {
            words: vec![word.clone()],
            start: word.start,
            end: word.end,
        });
    }
    set_times(&mut groups, duration);
    groups
}

fn ends_sentence(word: &str) -> bool {
    word.trim_end_matches(['»', '"', '”', ')', NO_BREAK_SPACE])
        .ends_with(['.', '?', '!', '…'])
}

/// Gives each group the time to be read, one after the other and within the clip.
fn set_times(groups: &mut [Group], duration: f64) {
    let words: usize = groups.iter().map(|group| group.words.len()).sum();
    // A clip too dense for that is shared between its words.
    let seconds_per_word = MIN_SECONDS_PER_WORD.min(duration / words.max(1) as f64);
    let reading_time = |group: &Group| group.words.len() as f64 * seconds_per_word;
    let mut earliest = 0.0;
    for group in groups.iter_mut() {
        group.start = group.start.max(earliest);
        earliest = group.start + reading_time(group);
    }
    let mut limit = duration;
    for group in groups.iter_mut().rev() {
        group.start = group.start.min(limit - reading_time(group)).max(0.0);
        limit = group.start;
    }
    for index in 0..groups.len() {
        let limit = groups.get(index + 1).map_or(duration, |next| next.start);
        let group = &mut groups[index];
        let end = group.end.max(group.start + reading_time(group));
        // Without a real silence, the text stays until the next one replaces it.
        group.end = if limit - end <= PAUSE {
            limit
        } else {
            end + HOLD
        };
    }
}

/// Measures the text as it will be drawn.
struct Font {
    face: Face<'static>,
}

impl Font {
    fn new() -> Self {
        Self {
            face: Face::parse(FONT, 0).expect("the font comes with the application"),
        }
    }

    /// The size to ask for in the ASS file: the height of a line, not of the font.
    fn ass_size(&self) -> f64 {
        // The Windows metrics are the ones the `ass` filter uses.
        let line = match self.face.tables().os2 {
            Some(os2) => f64::from(os2.windows_ascender()) - f64::from(os2.windows_descender()),
            None => f64::from(self.face.ascender()) - f64::from(self.face.descender()),
        };
        TEXT_SIZE * line / f64::from(self.face.units_per_em())
    }

    /// In pixels, with the outline.
    fn width(&self, text: &str) -> f64 {
        let units: f64 = text
            .chars()
            .map(|character| {
                let glyph = self.face.glyph_index(character);
                let advance = glyph.and_then(|glyph| self.face.glyph_hor_advance(glyph));
                // Drawn with another font, unknown here: at worst, it is as wide as high.
                advance.map_or(f64::from(self.face.units_per_em()), f64::from)
            })
            .sum();
        units * TEXT_SIZE / f64::from(self.face.units_per_em()) + f64::from(2 * OUTLINE)
    }

    fn fits(&self, line: &[Word]) -> bool {
        self.width(&join(line)) <= MAX_LINE_WIDTH
    }

    /// Places the words on one line, or on the two most even ones. Returns `None` when
    /// they need more room.
    fn lines<'a>(&self, words: &'a [Word]) -> Option<Vec<&'a [Word]>> {
        if self.fits(words) {
            return Some(vec![words]);
        }
        (1..words.len())
            .map(|split| vec![&words[..split], &words[split..]])
            .filter(|lines| lines.iter().all(|line| self.fits(line)))
            .min_by(|a, b| self.widest(a).total_cmp(&self.widest(b)))
    }

    fn widest(&self, lines: &[&[Word]]) -> f64 {
        let widths = lines.iter().map(|line| self.width(&join(line)));
        widths.fold(0.0, f64::max)
    }
}

fn join(words: &[Word]) -> String {
    let texts: Vec<&str> = words.iter().map(|word| &*word.text).collect();
    texts.join(" ")
}

/// When each word of a group is highlighted, until the next one: in milliseconds from the
/// beginning of the group.
fn highlights(group: &Group) -> Vec<u64> {
    let duration = group.end - group.start;
    let least = MIN_HIGHLIGHT_SECONDS.min(duration / group.words.len() as f64);
    let mut starts: Vec<f64> = Vec::new();
    for word in &group.words {
        // The text can appear a little before or after the first word.
        let start = starts.last().map_or(0.0, |previous| {
            (word.start - group.start).max(previous + least)
        });
        starts.push(start);
    }
    let mut limit = duration;
    for start in starts.iter_mut().rev() {
        *start = start.min(limit - least).max(0.0);
        limit = *start;
    }
    let milliseconds = |seconds: &f64| (seconds * 1000.0).round() as u64;
    starts.iter().map(milliseconds).collect()
}

/// The words of a group, each with the changes of its colour. The text itself is the same
/// all along, so nothing moves.
fn highlighted(group: &Group) -> Vec<String> {
    let starts = highlights(group);
    let word = |(index, word): (usize, &Word)| {
        let mut commands = match index {
            0 => format!("\\1c{ACCENT_COLOUR}"),
            _ => {
                let start = starts[index];
                format!("\\1c{COLOUR}\\t({start},{start},\\1c{ACCENT_COLOUR})")
            }
        };
        if let Some(end) = starts.get(index + 1) {
            commands += &format!("\\t({end},{end},\\1c{COLOUR})");
        }
        format!("{{{commands}}}{}", escape(&word.text))
    };
    group.words.iter().enumerate().map(word).collect()
}

fn document(groups: &[Group], font: &Font, style: SubtitleStyle, split: &[Range<usize>]) -> String {
    let size = font.ass_size();
    let mut document = format!(
        "[Script Info]\n\
         ScriptType: v4.00+\n\
         PlayResX: {WIDTH}\n\
         PlayResY: {HEIGHT}\n\
         WrapStyle: 2\n\
         ScaledBorderAndShadow: yes\n\
         \n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, BorderStyle, \
         Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Default,{FONT_NAME},{size:.1},&H00FFFFFF,&H00000000,1,\
         {OUTLINE},0,2,{MARGIN_SIDE},{MARGIN_SIDE},{MARGIN_BOTTOM},1\n\
         \n\
         [Events]\n\
         Format: Start, End, Style, Text\n"
    );
    for group in groups {
        let (lines, reduced) = match font.lines(&group.words) {
            Some(lines) => (lines, String::new()),
            // Only a word wider than the image: it is written smaller.
            None => {
                let size = size * MAX_LINE_WIDTH / font.width(&join(&group.words));
                (vec![&*group.words], format!("\\fs{size:.1}"))
            }
        };
        // The text does not move while it is read: its first image decides. The margin is for
        // the rounding of the times.
        let first_image = (group.start * f64::from(FRAME_RATE) - 0.01).ceil() as usize;
        let place = if split.iter().any(|images| images.contains(&first_image)) {
            format!("\\an5\\pos({},{})", WIDTH / 2, HEIGHT / 2)
        } else {
            String::new()
        };
        let words = match style {
            SubtitleStyle::WordGroups => {
                group.words.iter().map(|word| escape(&word.text)).collect()
            }
            SubtitleStyle::HighlightedWord => highlighted(group),
        };
        let mut words = words.into_iter();
        let lines: Vec<String> = lines
            .iter()
            .map(|line| {
                words
                    .by_ref()
                    .take(line.len())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        // The group grows to its size in 0.15 s.
        document += &format!(
            "Dialogue: {},{},Default,{{{place}{reduced}\\fscx70\\fscy70\\t(0,150,\\fscx100\\fscy100)}}{}\n",
            time(group.start),
            time(group.end),
            lines.join("\\N")
        );
    }
    document
}

/// Neutralises the characters that have a meaning in ASS.
fn escape(text: &str) -> String {
    let mut escaped = String::new();
    for character in text.chars() {
        match character {
            // An invisible character keeps the backslash apart from what follows.
            '\\' => escaped.push_str("\\\u{2060}"),
            '{' | '}' => escaped.extend(['\\', character]),
            _ => escaped.push(character),
        }
    }
    escaped
}

/// Writes `75.5` as `0:01:15.50`.
fn time(seconds: f64) -> String {
    let hundredths = (seconds * 100.0).round() as u64;
    let (seconds, hundredths) = (hundredths / 100, hundredths % 100);
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    format!(
        "{}:{:02}:{seconds:02}.{hundredths:02}",
        minutes / 60,
        minutes % 60
    )
}
