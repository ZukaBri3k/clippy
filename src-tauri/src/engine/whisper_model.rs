use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use super::diagnostic::Problem;

/// First bytes of a whisper.cpp model: the number 0x67676d6c, in little-endian order.
const MAGIC: [u8; 4] = *b"lmgg";
/// Vocabulary size from which whisper.cpp considers a model multilingual.
const MULTILINGUAL_VOCABULARY: i32 = 51865;

/// Recognises a model by its header, without loading its hundreds of megabytes.
pub(super) fn check(path: &Path) -> Result<(), Problem> {
    let mut header = [0; 8];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => Problem::FileNotFound,
            io::ErrorKind::UnexpectedEof | io::ErrorKind::IsADirectory => Problem::NotAWhisperModel,
            _ => Problem::FileUnreadable,
        })?;

    let [m0, m1, m2, m3, vocabulary @ ..] = header;
    if [m0, m1, m2, m3] != MAGIC {
        return Err(Problem::NotAWhisperModel);
    }
    if i32::from_le_bytes(vocabulary) < MULTILINGUAL_VOCABULARY {
        return Err(Problem::EnglishOnlyModel);
    }
    Ok(())
}
