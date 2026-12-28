use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::media_tools;
use super::project::ProjectError;

/// The local video a project works on. It is only referenced: never copied nor modified.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub path: PathBuf,
    /// In seconds.
    pub duration: f64,
    /// Size of the displayed image, after rotation and with square pixels.
    pub width: u32,
    pub height: u32,
    /// Average number of frames per second.
    pub frame_rate: f64,
    pub has_audio: bool,
    /// The brightness follows an HDR curve, PQ or HLG.
    pub hdr: bool,
}

/// The part of the FFprobe report that is used.
#[derive(Deserialize)]
struct Report {
    streams: Vec<Stream>,
    format: Format,
}

#[derive(Deserialize)]
struct Format {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct Stream {
    codec_type: Option<String>,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    sample_aspect_ratio: Option<String>,
    avg_frame_rate: Option<String>,
    color_transfer: Option<String>,
    #[serde(default)]
    disposition: Disposition,
    #[serde(default)]
    side_data_list: Vec<SideData>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Disposition {
    /// 1 for a still image such as the cover of an audio file.
    attached_pic: u8,
}

#[derive(Deserialize)]
struct SideData {
    /// In degrees, present on the display matrix only.
    rotation: Option<f64>,
}

impl Stream {
    fn is(&self, kind: &str) -> bool {
        self.codec_type.as_deref() == Some(kind)
    }

    /// Width and height of the image as a player shows it: pixels made square, then rotated.
    fn displayed_size(&self) -> (u32, u32) {
        let pixel_ratio = self
            .sample_aspect_ratio
            .as_deref()
            .and_then(|ratio| read_ratio(ratio, ':'))
            .unwrap_or(1.0);
        let width = (f64::from(self.width) * pixel_ratio).round() as u32;
        let rotation = self.side_data_list.iter().find_map(|data| data.rotation);
        let quarter_turns = (rotation.unwrap_or(0.0) / 90.0).round() as i32;
        if quarter_turns % 2 == 0 {
            (width, self.height)
        } else {
            (self.height, width)
        }
    }
}

pub(super) async fn analyse(ffprobe: &Path, path: &Path) -> Result<Source, ProjectError> {
    if !path.exists() {
        return Err(ProjectError::FileNotFound);
    }
    let report = media_tools::probe(ffprobe, path)
        .await
        .ok_or(ProjectError::UnreadableVideo)?;
    let report: Report =
        serde_json::from_str(&report).map_err(|_| ProjectError::UnreadableVideo)?;

    let video = report
        .streams
        .iter()
        .find(|stream| stream.is("video") && stream.disposition.attached_pic == 0)
        .ok_or(ProjectError::NoVideoTrack)?;

    let (width, height) = video.displayed_size();
    Ok(Source {
        path: path.to_owned(),
        duration: report
            .format
            .duration
            .and_then(|duration| duration.parse().ok())
            .ok_or(ProjectError::UnreadableVideo)?,
        width,
        height,
        frame_rate: video
            .avg_frame_rate
            .as_deref()
            .and_then(|rate| read_ratio(rate, '/'))
            .ok_or(ProjectError::UnreadableVideo)?,
        has_audio: report.streams.iter().any(|stream| stream.is("audio")),
        hdr: matches!(
            video.color_transfer.as_deref(),
            Some("smpte2084" | "arib-std-b67")
        ),
    })
}

/// Reads `30000/1001` or `4:3`. FFprobe writes `0/0` or `0:1` for an unknown value.
fn read_ratio(text: &str, separator: char) -> Option<f64> {
    let (numerator, denominator) = text.split_once(separator)?;
    let ratio = numerator.parse::<f64>().ok()? / denominator.parse::<f64>().ok()?;
    (ratio.is_finite() && ratio > 0.0).then_some(ratio)
}
