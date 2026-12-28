//! The files given to the user: their name, their control and their final place.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use super::generation::{FRAME_RATE, HEIGHT, SAMPLE_RATE, WIDTH};
use super::media_tools;

/// In characters, which are all ASCII once normalised.
const MAX_TITLE_LENGTH: usize = 60;

/// A finished and verified file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    pub path: PathBuf,
    /// The usual name of this export, when a file already had it.
    pub renamed_from: Option<String>,
    /// Subtitles were requested, but there was no speech to show.
    pub without_speech: bool,
    /// The subtitles come from a transcript that is only precise to the second.
    #[serde(default)]
    pub approximate_subtitles: bool,
}

/// Moves a finished file to the destination, under the first name that is free.
/// `position` is the one of the clip in the list, from 1. Returns the final path, and the
/// usual name when a file already had it.
pub(super) fn place(
    rendered: &Path,
    destination: &Path,
    position: usize,
    title: &str,
) -> io::Result<(PathBuf, Option<String>)> {
    let name = format!("{position:03}_{}", normalise(title));
    let usual_name = format!("{name}.mp4");
    let mut path = destination.join(&usual_name);
    let mut number = 1;
    // Creating the file reserves its name: another program cannot take it meanwhile.
    while let Err(error) = OpenOptions::new().write(true).create_new(true).open(&path) {
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error);
        }
        number += 1;
        path = destination.join(format!("{name}-{number}.mp4"));
    }
    fs::rename(rendered, &path).inspect_err(|_| {
        let _ = fs::remove_file(&path);
    })?;
    Ok((path, (number > 1).then_some(usual_name)))
}

/// Writes `L'été à Nîmes` as `l-ete-a-nimes`.
fn normalise(title: &str) -> String {
    let mut name = String::new();
    // Decomposed, `é` is an `e` followed by an accent.
    for character in title.to_lowercase().nfd() {
        match character {
            'a'..='z' | '0'..='9' => name.push(character),
            'œ' => name.push_str("oe"),
            'æ' => name.push_str("ae"),
            'ß' => name.push_str("ss"),
            accent if is_combining_mark(accent) => {}
            _ if name.is_empty() || name.ends_with('-') => {}
            _ => name.push('-'),
        }
    }
    name.truncate(MAX_TITLE_LENGTH);
    match name.trim_end_matches('-') {
        "" => "clip".to_owned(),
        name => name.to_owned(),
    }
}

/// The part of the FFprobe report that is checked.
#[derive(Debug, Deserialize)]
struct Report {
    streams: Vec<Stream>,
    format: Format,
}

#[derive(Debug, Deserialize)]
struct Format {
    format_name: String,
}

#[derive(Debug, Deserialize)]
struct Stream {
    index: u32,
    codec_name: Option<String>,
    duration: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    pix_fmt: Option<String>,
    avg_frame_rate: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
}

impl Stream {
    /// Whether this stream lasts as long as requested, to within one image.
    fn lasts(&self, expected: f64) -> bool {
        let duration = self.duration.as_deref().and_then(|text| text.parse().ok());
        duration
            .is_some_and(|duration: f64| (duration - expected).abs() <= 1.0 / f64::from(FRAME_RATE))
    }
}

/// Checks that the file is complete and has the format of an export. The error tells what
/// was found instead.
pub(super) async fn verify(ffprobe: &Path, file: &Path, duration: f64) -> Result<(), String> {
    let report = media_tools::probe(ffprobe, file)
        .await
        .ok_or("FFprobe ne peut pas lire le fichier")?;
    let report: Report = serde_json::from_str(&report).map_err(|error| error.to_string())?;
    let [video, audio] = &report.streams[..] else {
        return Err(format!("{report:?}"));
    };
    let expected = report
        .format
        .format_name
        .split(',')
        .any(|name| name == "mp4")
        && video.codec_name.as_deref() == Some("h264")
        && (video.width, video.height) == (Some(WIDTH), Some(HEIGHT))
        && video.pix_fmt.as_deref() == Some("yuv420p")
        && video.avg_frame_rate == Some(format!("{FRAME_RATE}/1"))
        && audio.codec_name.as_deref() == Some("aac")
        && audio.sample_rate == Some(SAMPLE_RATE.to_string())
        && audio.channels == Some(2)
        && video.lasts(duration)
        && audio.lasts(duration);
    if !expected {
        return Err(format!(
            "durée attendue : {duration} s, fichier obtenu : {report:?}"
        ));
    }
    if !media_tools::can_decode(ffprobe, file, video.index).await {
        return Err("l'image ne peut pas être décodée".to_owned());
    }
    Ok(())
}
