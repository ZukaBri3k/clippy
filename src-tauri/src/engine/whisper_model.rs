use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

use super::diagnostic::Problem;

/// First bytes of a whisper.cpp model: the number 0x67676d6c, in little-endian order.
const MAGIC: [u8; 4] = *b"lmgg";
/// Vocabulary size from which whisper.cpp considers a model multilingual.
const MULTILINGUAL_VOCABULARY: u64 = 51865;

/// A complete multilingual model.
pub(super) struct WhisperModel {
    pub path: PathBuf,
    /// How whisper.cpp names the way to align the words of this model with the sound. `None`
    /// when it knows none, as for the distilled models.
    pub alignment: Option<&'static str>,
}

impl WhisperModel {
    /// Whether it tells when each word is spoken, precisely enough to highlight it.
    pub(super) fn times_words(&self) -> bool {
        self.alignment.is_some()
    }
}

/// Recognises a complete multilingual model. whisper.cpp crashes on a truncated one, so the
/// whole structure is followed, skipping the weights: this stays fast on a large file.
pub(super) fn check(path: &Path) -> Result<WhisperModel, Problem> {
    let mut model = ModelReader::open(path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => Problem::FileNotFound,
        _ => Problem::FileUnreadable,
    })?;

    match model.read::<4>() {
        Ok(MAGIC) => {}
        Err(error) if error.kind() != io::ErrorKind::UnexpectedEof => {
            return Err(match error.kind() {
                io::ErrorKind::IsADirectory => Problem::NotAWhisperModel,
                _ => Problem::FileUnreadable,
            });
        }
        _ => return Err(Problem::NotAWhisperModel),
    }

    let parameters = model
        .follow_structure()
        .map_err(|error| match error.kind() {
            io::ErrorKind::UnexpectedEof => Problem::IncompleteModel,
            io::ErrorKind::InvalidData => Problem::NotAWhisperModel,
            _ => Problem::FileUnreadable,
        })?;
    if parameters.vocabulary < MULTILINGUAL_VOCABULARY {
        return Err(Problem::EnglishOnlyModel);
    }
    Ok(WhisperModel {
        path: path.to_owned(),
        alignment: parameters.alignment(),
    })
}

/// What tells the published models apart.
struct Parameters {
    vocabulary: u64,
    text_state: u64,
    text_layers: u64,
    mels: u64,
}

impl Parameters {
    fn alignment(&self) -> Option<&'static str> {
        Some(match (self.text_state, self.text_layers, self.mels) {
            (384, 4, 80) => "tiny",
            (512, 6, 80) => "base",
            (768, 12, 80) => "small",
            (1024, 24, 80) => "medium",
            // The first version has the same parameters, but nobody uses it any more.
            (1280, 32, 80) => "large.v2",
            (1280, 32, 128) => "large.v3",
            (1280, 4, 128) => "large.v3.turbo",
            _ => return None,
        })
    }
}

struct ModelReader {
    file: BufReader<File>,
    remaining: u64,
}

impl ModelReader {
    fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        Ok(Self {
            remaining: file.metadata()?.len(),
            file: BufReader::new(file),
        })
    }

    /// Goes through the sections in the order whisper.cpp loads them, after the magic
    /// number: parameters, mel filters, tokens, tensors.
    fn follow_structure(&mut self) -> io::Result<Parameters> {
        let vocabulary = self.read_count()?;
        // About the sound, then the length of the text.
        self.skip(5 * 4)?;
        let text_state = self.read_count()?;
        self.skip(4)?;
        let parameters = Parameters {
            vocabulary,
            text_state,
            text_layers: self.read_count()?,
            mels: self.read_count()?,
        };
        self.skip(4)?;

        let (mels, bins) = (self.read_count()?, self.read_count()?);
        self.skip(product([mels, bins, 4])?)?;

        for _ in 0..self.read_count()? {
            let length = self.read_count()?;
            self.skip(length)?;
        }

        loop {
            let dimensions = self.read_count()?;
            let name_length = self.read_count()?;
            let kind = self.read_count()?;
            if dimensions > 4 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut elements = 1;
            for _ in 0..dimensions {
                elements = product([elements, self.read_count()?, 1])?;
            }
            self.skip(name_length)?;

            let Some((block_elements, block_bytes)) = block_size(kind) else {
                // A type added to ggml later: the rest cannot be measured.
                return Ok(parameters);
            };
            self.skip(product([elements / block_elements, block_bytes, 1])?)?;
            if self.remaining == 0 {
                return Ok(parameters);
            }
        }
    }

    fn read<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut bytes = [0; N];
        self.file.read_exact(&mut bytes)?;
        self.remaining = self.remaining.saturating_sub(N as u64);
        Ok(bytes)
    }

    fn read_count(&mut self) -> io::Result<u64> {
        u64::try_from(i32::from_le_bytes(self.read()?))
            .map_err(|_| io::ErrorKind::InvalidData.into())
    }

    fn skip(&mut self, length: u64) -> io::Result<()> {
        if length > self.remaining {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.remaining -= length;
        self.file.seek_relative(length as i64)
    }
}

fn product(factors: [u64; 3]) -> io::Result<u64> {
    factors
        .into_iter()
        .try_fold(1, u64::checked_mul)
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// Elements and bytes per block of the ggml types used by whisper.cpp models.
fn block_size(kind: u64) -> Option<(u64, u64)> {
    Some(match kind {
        0 => (1, 4),   // F32
        1 => (1, 2),   // F16
        2 => (32, 18), // Q4_0
        3 => (32, 20), // Q4_1
        6 => (32, 22), // Q5_0
        7 => (32, 24), // Q5_1
        8 => (32, 34), // Q8_0
        _ => return None,
    })
}
