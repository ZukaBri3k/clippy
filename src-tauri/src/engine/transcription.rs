//! Turns the sound of a clip into timed words. The rest of the engine only knows
//! [`Transcriber`], so that the tool behind it can be replaced.

use std::ffi::OsString;
use std::fs;
use std::future::Future;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use serde::{Deserialize, Serialize};

use super::generation::audio_filter;
use super::media_tools;
use super::whisper_model::WhisperModel;

/// What Whisper works with.
const SAMPLE_RATE: u32 = 16_000;

/// The least amplitude that can be heard: 46 dB below the loudest sound.
const AUDIBLE: u16 = 164;

/// What a voice is at least, compared with the loudest sound of the clip: 35 dB below. A
/// pause is rarely silent.
const QUIET: f64 = 0.0178;
/// How long a pause lasts at least. Some consonants are silent for a shorter time.
const SILENCE_SECONDS: f64 = 0.3;

/// The longest a word is taken to last, in seconds, when the pause before it is not silent.
const LONGEST_START: f64 = 0.25;
/// Same, for each of its characters.
const LONGEST_CHARACTER: f64 = 0.07;

/// Beyond this duration, in seconds, two words in a row are not speech.
const INVENTED_WORD_SECONDS: f64 = 2.5;

/// The language spoken in the source. Nothing is translated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "fr")]
    French,
    #[serde(rename = "en")]
    English,
}

impl Language {
    fn code(self) -> &'static str {
        match self {
            Self::French => "fr",
            Self::English => "en",
        }
    }
}

/// A word and when it is spoken, in seconds from the beginning of the sound.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

/// The words in the order they are spoken, none when nobody speaks. The error is the
/// technical report of the tool.
pub type Transcription<'a> = Pin<Box<dyn Future<Output = Result<Vec<Word>, String>> + Send + 'a>>;

pub trait Transcriber: Send + Sync {
    /// `audio` is a WAV file that only holds the sound of the clip.
    fn transcribe<'a>(&'a self, audio: &'a Path, language: Language) -> Transcription<'a>;
}

/// The command line program of whisper.cpp.
pub(super) struct WhisperCli {
    pub program: PathBuf,
    pub model: WhisperModel,
}

impl Transcriber for WhisperCli {
    fn transcribe<'a>(&'a self, audio: &'a Path, language: Language) -> Transcription<'a> {
        Box::pin(self.run(audio, language))
    }
}

impl WhisperCli {
    async fn run(&self, audio: &Path, language: Language) -> Result<Vec<Word>, String> {
        let sound = fs::read(audio).map_err(|error| error.to_string())?;
        if is_silent(&sound) {
            return Ok(Vec::new());
        }
        // The program adds the extension itself.
        let report = audio.with_extension("");
        let mut arguments: Vec<OsString> = vec![
            "--model".into(),
            self.model.path.clone().into(),
            "--language".into(),
            language.code().into(),
            // The most likely text at each step: faster, and it leaves out fewer sentences.
            "--beam-size".into(),
            "1".into(),
            "--best-of".into(),
            "1".into(),
            "--output-json-full".into(),
            "--output-file".into(),
            report.clone().into(),
        ];
        if let Some(preset) = self.model.alignment {
            // The two options cannot be used together.
            arguments.extend(["--no-flash-attn".into(), "--dtw".into(), preset.into()]);
        }
        arguments.extend(["--file".into(), audio.into()]);
        let log = media_tools::run_to_end(&self.program, &arguments)
            .await
            .map_err(|log| without_loading_messages(&log))?;

        // The program can fail without telling it otherwise than by its messages.
        let report = fs::read(report.with_extension("json"))
            .map_err(|error| format!("{}\n{error}", without_loading_messages(&log)))?;
        let spoken = read_report(&report)
            .map_err(|error| format!("réponse illisible de Whisper : {error}"))?;
        if is_invented(&spoken) {
            return Ok(Vec::new());
        }
        Ok(place(spoken, &silences(&sound)))
    }
}

/// What `--output-json-full` writes, among other things.
#[derive(Deserialize)]
struct Report {
    transcription: Vec<Segment>,
}

#[derive(Deserialize)]
struct Segment {
    tokens: Vec<Token>,
}

/// A piece of a word.
#[derive(Deserialize)]
struct Token {
    text: String,
    offsets: Offsets,
    /// When it is over, in hundredths of a second, or -1 without alignment.
    t_dtw: i64,
}

/// In milliseconds. These times are often wrong around the silences.
#[derive(Deserialize)]
struct Offsets {
    from: f64,
    to: f64,
}

/// A word as whisper.cpp gives it, in seconds.
struct Spoken {
    text: Vec<u8>,
    rough_start: f64,
    rough_end: f64,
    /// `None` when the model cannot be aligned with the sound.
    aligned_end: Option<f64>,
}

fn read_report(report: &[u8]) -> serde_json::Result<Vec<Spoken>> {
    // A token can end in the middle of a character, so this is not always valid text. Each
    // byte is read as a character, then the words are put back together.
    let text: String = report
        .iter()
        .map(|byte| char::from(if byte.is_ascii_control() { b' ' } else { *byte }))
        .collect();
    let report: Report = serde_json::from_str(&text)?;

    let mut words: Vec<Spoken> = Vec::new();
    for token in report.transcription.iter().flat_map(|part| &part.tokens) {
        // Such as `[_BEG_]`, which marks a time.
        if token.text.is_empty() || token.text.starts_with("[_") {
            continue;
        }
        let bytes: Vec<u8> = token.text.chars().map(|c| c as u8).collect();
        let aligned_end = (token.t_dtw >= 0).then_some(token.t_dtw as f64 / 100.0);
        let rough_end = token.offsets.to / 1000.0;
        match words.last_mut() {
            Some(word) if !token.text.starts_with(' ') => {
                word.text.extend(&bytes);
                // The time of a punctuation mark is the pause that follows the word.
                if !is_punctuation(&bytes) {
                    word.rough_end = rough_end;
                    word.aligned_end = aligned_end;
                }
            }
            _ => words.push(Spoken {
                text: bytes,
                rough_start: token.offsets.from / 1000.0,
                rough_end,
                aligned_end,
            }),
        }
    }
    Ok(words)
}

/// A part of a character is not one: it belongs to a letter.
fn is_punctuation(text: &[u8]) -> bool {
    str::from_utf8(text).is_ok_and(|text| !text.chars().any(char::is_alphanumeric))
}

/// Over music, Whisper invents a short sentence that lasts as long as the clip.
fn is_invented(words: &[Spoken]) -> bool {
    let stretched = |word: &Spoken| word.rough_end - word.rough_start > INVENTED_WORD_SECONDS;
    words.len() > 1 && words.iter().all(stretched)
}

/// The alignment only tells when a word is over. It starts after the previous one, or after
/// the silence that separates them.
fn place(spoken: Vec<Spoken>, silences: &[Range<f64>]) -> Vec<Word> {
    let mut previous_end = 0.0_f64;
    let words = spoken.into_iter().map(|word| {
        let text = String::from_utf8_lossy(&word.text).trim().to_owned();
        let Some(end) = word.aligned_end else {
            return Word {
                text,
                start: word.rough_start,
                end: word.rough_end,
            };
        };
        let end = end.max(previous_end);
        let between = |silence: &&Range<f64>| silence.end < end;
        let resumed = silences.iter().rfind(between).map_or(0.0, |s| s.end);
        // A pause can be covered by music or laughter.
        let longest = LONGEST_START + LONGEST_CHARACTER * text.chars().count() as f64;
        let start = previous_end.max(resumed).max(end - longest);
        previous_end = end;
        Word { text, start, end }
    });
    words.collect()
}

/// The periods, in seconds, without any sound as loud as a voice.
fn silences(wav: &[u8]) -> Vec<Range<f64>> {
    let (samples, _) = samples(wav).unwrap_or_default().as_chunks::<2>();
    let amplitude = |sample: &[u8; 2]| i16::from_le_bytes(*sample).unsigned_abs();
    let loudest = samples.iter().map(amplitude).max().unwrap_or_default();
    let quiet = f64::from(loudest) * QUIET;
    let seconds = |index: usize| index as f64 / f64::from(SAMPLE_RATE);
    let mut silences = Vec::new();
    let mut start = 0;
    for (index, sample) in samples.iter().enumerate() {
        if f64::from(amplitude(sample)) >= quiet {
            if seconds(index - start) >= SILENCE_SECONDS {
                silences.push(seconds(start)..seconds(index));
            }
            start = index + 1;
        }
    }
    silences
}

/// Whether nothing can be heard in a WAV file. Whisper invents a sentence in that case.
fn is_silent(wav: &[u8]) -> bool {
    let (samples, _) = samples(wav).unwrap_or_default().as_chunks::<2>();
    samples
        .iter()
        .all(|sample| i16::from_le_bytes(*sample).unsigned_abs() < AUDIBLE)
}

/// Finds the section of a WAV file that holds the sound. Others can come before it.
fn samples(wav: &[u8]) -> Option<&[u8]> {
    let mut sections = wav.get(12..)?;
    loop {
        let (name, rest) = sections.split_first_chunk::<4>()?;
        let (size, content) = rest.split_first_chunk::<4>()?;
        if name == b"data" {
            return Some(content);
        }
        let size = u32::from_le_bytes(*size) as usize;
        // Sections are aligned on two bytes.
        sections = content.get(size + size % 2..)?;
    }
}

/// Whisper describes the graphics card at length before it reports an error.
fn without_loading_messages(log: &str) -> String {
    log.lines()
        .filter(|line| {
            let loading = [
                "ggml_",
                "load_backend",
                "whisper_init",
                "whisper_model_load",
            ];
            !loading.iter().any(|prefix| line.starts_with(prefix))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Writes the sound of a clip as [`Transcriber::transcribe`] expects it. `start` and
/// `duration` are in seconds.
pub(super) async fn extract_audio(
    ffmpeg: &Path,
    source: &Path,
    start: f64,
    duration: f64,
    output: &Path,
) -> Result<(), String> {
    let filter = audio_filter(SAMPLE_RATE, duration);
    let sample_rate = SAMPLE_RATE.to_string();
    let start = start.to_string();
    let source = source.to_string_lossy();
    let arguments = [
        "-noaccurate_seek",
        "-ss",
        &start,
        "-i",
        &source,
        "-map",
        "0:a:0",
        "-af",
        &filter,
        "-ac",
        "1",
        "-ar",
        &sample_rate,
        "-c:a",
        "pcm_s16le",
    ]
    .map(str::to_owned);
    media_tools::render(ffmpeg, &arguments, output, |_| {}).await
}
