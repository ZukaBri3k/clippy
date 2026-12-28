//! The timed text of the source, given by the user: an SRT file, or a text with its times.

use serde::{Deserialize, Serialize};

use super::transcription::Word;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transcript {
    /// Changes at each import, to tell which one was used by an export.
    pub id: String,
    pub format: TranscriptFormat,
    /// In the order of the source, without overlap.
    pub entries: Vec<TranscriptEntry>,
    /// The lines that were not understood, and are therefore left out.
    pub ignored: Vec<IgnoredLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TranscriptFormat {
    /// To the millisecond.
    Srt,
    /// Such as the transcript shown by YouTube: only precise to the second.
    TimedText,
}

/// In seconds from the beginning of the source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TranscriptEntry {
    pub start: f64,
    /// `None` for a last entry whose end is unknown.
    pub end: Option<f64>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IgnoredLine {
    /// Position in the imported text, from 1.
    pub line: usize,
    pub text: String,
}

/// The longest a word is taken to last, in seconds, when the end of its entry is not known:
/// the next one can start long after the last word.
const USUAL_WORD_SECONDS: f64 = 0.6;
/// How much of a word must be in the clip, in seconds, when it is less than half of it.
const ENOUGH_SECONDS: f64 = 0.5;

impl Transcript {
    /// Whether its times are too rough for subtitles: the transcription is better.
    pub(super) fn is_approximate(&self) -> bool {
        self.format == TranscriptFormat::TimedText
    }

    /// The words spoken from `start` and during `duration`, in seconds, with the times of a
    /// clip that starts there. Within an entry, they are spread according to their length.
    pub(super) fn words(&self, start: f64, duration: f64) -> Vec<Word> {
        let mut words = Vec::new();
        for entry in &self.entries {
            let texts: Vec<&str> = entry.text.split_whitespace().collect();
            let usual = USUAL_WORD_SECONDS * texts.len() as f64;
            let length = match entry.end {
                Some(end) if self.is_approximate() => usual.min(end - entry.start),
                Some(end) => end - entry.start,
                None => usual,
            };
            // The space counts too: even the shortest word takes time.
            let weight = |text: &str| text.chars().count() as f64 + 1.0;
            let total: f64 = texts.iter().map(|text| weight(text)).sum();
            let mut position = entry.start - start;
            for text in texts {
                let word_length = length * weight(text) / total;
                let word = Word {
                    text: text.to_owned(),
                    start: position.max(0.0),
                    end: (position + word_length).min(duration),
                };
                // A short word cut by a limit of the clip belongs to the side that has most
                // of it.
                if word.end - word.start >= ENOUGH_SECONDS.min(word_length / 2.0) {
                    words.push(word);
                }
                position += word_length;
            }
        }
        words
    }
}

/// Reads an SRT or a text with times, whichever it is. The error holds the lines that were
/// not understood, when nothing else was found.
pub(super) fn read(text: &str) -> Result<Transcript, Vec<IgnoredLine>> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = text.split('\n').map(str::trim).collect();
    let format = if lines.iter().any(|line| is_srt(line)) {
        TranscriptFormat::Srt
    } else {
        TranscriptFormat::TimedText
    };
    let (entries, ignored) = match format {
        TranscriptFormat::Srt => read_srt(&lines),
        TranscriptFormat::TimedText => read_timed_text(&lines),
    };
    let entries = in_sequence(entries);
    let ignored = ignored.into_iter().map(|index| IgnoredLine {
        line: index + 1,
        text: lines[index].to_owned(),
    });
    if entries.is_empty() {
        return Err(ignored.collect());
    }
    Ok(Transcript {
        id: uuid::Uuid::new_v4().to_string(),
        format,
        entries,
        ignored: ignored.collect(),
    })
}

/// Returns the entries, and the index of the lines that belong to none.
fn read_srt(lines: &[&str]) -> (Vec<TranscriptEntry>, Vec<usize>) {
    let mut entries: Vec<TranscriptEntry> = Vec::new();
    let mut ignored = Vec::new();
    // Whether the next lines are the text of the last entry.
    let mut open = false;
    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            open &= entries.last().is_some_and(|entry| entry.text.is_empty());
        } else if is_period(line) {
            let period = read_period(line);
            open = period.is_some();
            match period {
                Some((start, end)) => entries.push(TranscriptEntry {
                    start,
                    end,
                    text: String::new(),
                }),
                None => ignored.push(index),
            }
        } else if is_entry_number(lines, index) {
            // The times that follow are enough.
        } else if let Some(entry) = entries.last_mut().filter(|_| open) {
            append(
                &mut entry.text,
                without_dash(without_formatting(line).trim()),
            );
        } else {
            ignored.push(index);
        }
    }
    (entries, ignored)
}

/// Whether this line gives the times of an SRT entry, even with a wrong arrow or end.
fn is_srt(line: &str) -> bool {
    let is_time = |text: &str| read_time(text.trim()).is_some();
    let starts_period = line
        .split_once("-->")
        .is_some_and(|(start, _)| is_time(start));
    let parts: Vec<&str> = line.split_whitespace().collect();
    let has_two_times = matches!(parts[..], [start, _, end, ..]
        if start.contains([',', '.']) && is_time(start) && is_time(end));
    starts_period || has_two_times
}

/// Whether this line is meant to give the times of an entry, even with a mistake.
fn is_period(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or_default();
    line.contains("-->") || (first.contains([',', '.']) && read_time(first).is_some())
}

/// Reads `00:00:01,500 --> 00:00:03,000`, which can be followed by a position.
fn read_period(line: &str) -> Option<(f64, Option<f64>)> {
    let (start, end) = line.split_once("-->")?;
    let start = read_time(start.trim())?;
    let end = end.split_whitespace().next().map(read_time);
    match end {
        None => Some((start, None)),
        Some(end) => Some((start, Some(end.filter(|end| *end > start)?))),
    }
}

/// Tells the number of an entry, just before its times, from a text made of digits.
fn is_entry_number(lines: &[&str], index: usize) -> bool {
    let is_blank = |line: &&&str| line.is_empty();
    let blanks = lines[index + 1..].iter().take_while(is_blank).count();
    let next = lines.get(index + 1 + blanks);
    let begins = index == 0 || lines[index - 1].is_empty();
    lines[index].chars().all(|c| c.is_ascii_digit())
        && next.is_some_and(|line| is_period(line))
        && (blanks == 0 || begins)
}

/// Returns the entries, and the index of the lines that belong to none.
fn read_timed_text(lines: &[&str]) -> (Vec<TranscriptEntry>, Vec<usize>) {
    let mut entries: Vec<TranscriptEntry> = Vec::new();
    let mut ignored = Vec::new();
    // Whether the last time was understood: the lines that follow a wrong one are lost.
    let mut open = false;
    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        if let Some((time, text)) = split_stuck_time(line).or_else(|| split_time(line)) {
            let start = read_time(time);
            open = start.is_some();
            match start {
                Some(start) => entries.push(TranscriptEntry {
                    start,
                    end: None,
                    text: text.to_owned(),
                }),
                None => ignored.push(index),
            }
        } else if let Some(entry) = entries.last_mut().filter(|_| open) {
            // YouTube repeats the time in words, for the screen readers.
            let text = entry
                .text
                .is_empty()
                .then(|| without_time_in_words(line, entry.start))
                .flatten()
                // Otherwise it is a sentence, such as `5 secondes plus tard`.
                .filter(|text| !text.starts_with(char::is_whitespace))
                .unwrap_or(line);
            append(&mut entry.text, without_dash(text));
        } else {
            ignored.push(index);
        }
    }
    (entries, ignored)
}

/// Splits `[1:15] - Bonjour` into `1:15` and `Bonjour`. The time may be wrong. Returns
/// `None` when the line does not begin with one.
fn split_time(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start_matches(['[', '(']);
    let is_text = |c: char| !c.is_ascii_digit() && ![':', '.', ','].contains(&c);
    let (time, text) = line.split_at(line.find(is_text).unwrap_or(line.len()));
    let time = time.trim_end_matches([':', '.', ',']);
    let (first, rest) = time.split_once(':')?;
    let is_time = !first.is_empty() && rest.starts_with(|c: char| c.is_ascii_digit());
    let separators = [']', ')', '-', '–', '—', '|', ' ', '\t'];
    is_time.then_some((time, text.trim_start_matches(separators)))
}

/// Splits `0:077 secondesBonjour` into `0:07` and `Bonjour`: this is what a copy from
/// YouTube gives. Returns `None` when the time is not followed by the same one in words.
fn split_stuck_time(line: &str) -> Option<(&str, &str)> {
    let colon = line.find(':')?;
    // After the first colon, `ss` or `mm:ss`.
    [3, 6].into_iter().find_map(|length| {
        let (time, rest) = line.split_at_checked(colon + length)?;
        Some((time, without_time_in_words(rest, read_time(time)?)?))
    })
}

/// Leaves out `1 minute et 5 secondes`, in French or in English, at the beginning of a text
/// that can be stuck to it. Returns `None` when the text does not begin with this time.
fn without_time_in_words(text: &str, time: f64) -> Option<&str> {
    let (mut seconds, mut rest) = read_duration(text)?;
    while let Some((more, after)) = [", ", " et ", " and ", " "]
        .iter()
        .find_map(|separator| read_duration(rest.strip_prefix(separator)?))
    {
        seconds += more;
        rest = after;
    }
    (seconds == time).then_some(rest)
}

/// Reads `5 secondes` at the beginning of a text, and returns what follows.
fn read_duration(text: &str) -> Option<(f64, &str)> {
    let (number, rest) = text.split_at(text.find(|c: char| !c.is_ascii_digit())?);
    let number: u32 = number.parse().ok()?;
    let rest = rest.strip_prefix(char::is_whitespace)?;
    [
        ("heure", "hour", 3600.0),
        ("minute", "minute", 60.0),
        ("seconde", "second", 1.0),
    ]
    .into_iter()
    .find_map(|(french, english, seconds)| {
        // The mark of the plural is known, so that it is not taken from the text.
        let french = format!("{french}{}", if number > 1 { "s" } else { "" });
        let english = format!("{english}{}", if number == 1 { "" } else { "s" });
        let rest = rest
            .strip_prefix(&*french)
            .or_else(|| rest.strip_prefix(&*english))?;
        Some((f64::from(number) * seconds, rest))
    })
}

/// Reads `m:ss` or `h:mm:ss`, with or without decimals, in seconds.
fn read_time(text: &str) -> Option<f64> {
    let is_number = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    let (whole, decimals) = text.split_once([',', '.']).unwrap_or((text, "0"));
    let parts: Vec<&str> = whole.split(':').collect();
    let (hours, minutes, seconds) = match parts[..] {
        [minutes, seconds] => ("0", minutes, seconds),
        [hours, minutes, seconds] if minutes.len() == 2 => (hours, minutes, seconds),
        _ => return None,
    };
    if ![hours, minutes, seconds, decimals]
        .into_iter()
        .all(is_number)
        || seconds.len() != 2
    {
        return None;
    }
    let minutes: u32 = minutes.parse().ok()?;
    let whole_seconds: u32 = seconds.parse().ok()?;
    // Without hours, there can be more than 59 minutes.
    if whole_seconds > 59 || (parts.len() == 3 && minutes > 59) {
        return None;
    }
    let hours: u32 = hours.parse().ok()?;
    // Read at once, so that 1.1 s is exactly the number written `1.1`.
    let seconds = u64::from(hours) * 3600 + u64::from(minutes) * 60 + u64::from(whole_seconds);
    format!("{seconds}.{decimals}").parse().ok()
}

/// Puts the entries in the order of the source and cuts those that overlap. An entry without
/// end stops at the next one.
fn in_sequence(mut entries: Vec<TranscriptEntry>) -> Vec<TranscriptEntry> {
    entries.sort_by(|a, b| a.start.total_cmp(&b.start));
    // Spoken at the same time, or in the same second: none can be cut.
    entries.dedup_by(|next, entry| {
        let together = next.start == entry.start;
        if together {
            append(&mut entry.text, &next.text);
            entry.end = match (entry.end, next.end) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            };
        }
        together
    });
    for index in 1..entries.len() {
        let limit = entries[index].start;
        let entry = &mut entries[index - 1];
        entry.end = Some(entry.end.map_or(limit, |end| end.min(limit)));
    }
    entries.retain(|entry| !entry.text.is_empty());
    entries
}

fn append(text: &mut String, line: &str) {
    if !text.is_empty() && !line.is_empty() {
        text.push(' ');
    }
    text.push_str(line);
}

/// Leaves out the dash that begins the line of a dialogue.
fn without_dash(line: &str) -> &str {
    match line.strip_prefix(['-', '–', '—']) {
        Some(rest) if rest.starts_with(char::is_whitespace) => rest.trim_start(),
        _ => line,
    }
}

/// Leaves out the tags of SRT, such as `<i>` and `{\an8}`.
fn without_formatting(line: &str) -> String {
    let mut text = String::new();
    let mut rest = line;
    while let Some(position) = rest.find(['<', '{']) {
        let (before, tag) = rest.split_at(position);
        text += before;
        let closing = if tag.starts_with('<') { '>' } else { '}' };
        let length = tag.find(closing).map(|end| end + 1);
        let length = length.filter(|length| is_formatting(&tag[1..length - 1]));
        if length.is_none() {
            text.push_str(&tag[..1]);
        }
        rest = &tag[length.unwrap_or(1)..];
    }
    text + rest
}

/// `tag` is what stands between the marks.
fn is_formatting(tag: &str) -> bool {
    let name = tag.trim_start_matches('/').split_whitespace().next();
    let name = name.unwrap_or_default().to_lowercase();
    tag.starts_with('\\') || ["b", "i", "u", "s", "font"].contains(&&*name)
}

/// Decodes the content of a file. Many SRT files are not in UTF-8. Returns `None` when it is
/// not a text.
pub(super) fn decode(bytes: &[u8]) -> Option<String> {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        // The first bytes tell when it is in UTF-16.
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    };
    (!text.contains('\0')).then_some(text)
}
