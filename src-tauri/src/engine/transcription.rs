//! Turns the sound of a clip into timed words. The rest of the engine only knows
//! [`Transcriber`], so that the tool behind it can be replaced.

use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use serde::{Deserialize, Serialize};

use super::generation::audio_filter;
use super::media_tools;

/// What Whisper works with.
const SAMPLE_RATE: u32 = 16_000;

/// The least amplitude that can be heard: 46 dB below the loudest sound.
const AUDIBLE: u16 = 164;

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

/// The `whisper` filter of FFmpeg.
pub(super) struct WhisperFilter {
    pub ffmpeg: PathBuf,
    pub model: PathBuf,
}

impl Transcriber for WhisperFilter {
    fn transcribe<'a>(&'a self, audio: &'a Path, language: Language) -> Transcription<'a> {
        Box::pin(self.run(audio, language))
    }
}

impl WhisperFilter {
    async fn run(&self, audio: &Path, language: Language) -> Result<Vec<Word>, String> {
        let sound = fs::read(audio).map_err(|error| error.to_string())?;
        if is_silent(&sound) {
            return Ok(Vec::new());
        }
        let seconds = sound.len() as f64 / f64::from(SAMPLE_RATE * 2);
        let segments = audio.with_extension("json");
        // Segments of one character at most are cut after each word, with its own times.
        // The queue holds the whole clip: a shorter one would cut words in two.
        let filter = format!(
            "whisper=model={}:language={}:queue={}:max_len=1:format=json:destination={}",
            media_tools::filter_value(&self.model),
            language.code(),
            seconds.ceil() + 5.0,
            media_tools::filter_value(&segments),
        );
        let audio = audio.to_string_lossy();
        let arguments = ["-i", &audio, "-af", &filter, "-f", "null"].map(str::to_owned);
        media_tools::render(&self.ffmpeg, &arguments, Path::new("-"), |_| {})
            .await
            .map_err(|log| without_loading_messages(&log))?;

        let segments = fs::read_to_string(&segments).map_err(|error| error.to_string())?;
        segments
            .lines()
            .map(|line| {
                read_word(line).ok_or_else(|| format!("réponse illisible de Whisper : {line}"))
            })
            .collect()
    }
}

/// Reads `{"start":60,"end":270,"text":"Genre","language":"fr"}`, whose times are in
/// milliseconds. This is not always JSON: FFmpeg does not escape the text.
fn read_word(line: &str) -> Option<Word> {
    let (start, rest) = line.strip_prefix("{\"start\":")?.split_once(",\"end\":")?;
    let (end, rest) = rest.split_once(",\"text\":\"")?;
    // FFmpeg 8.0 does not write the language.
    let text = match rest.rsplit_once("\",\"language\":") {
        Some((text, _)) => text,
        None => rest.strip_suffix("\"}")?,
    };
    Some(Word {
        text: text.to_owned(),
        start: start.parse::<f64>().ok()? / 1000.0,
        end: end.parse::<f64>().ok()? / 1000.0,
    })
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
        .filter(|line| !line.starts_with("ggml_") && !line.starts_with("load_backend"))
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
