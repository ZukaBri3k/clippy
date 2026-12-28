use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::framing::ZONE_RATIO;
use super::media_tools;
use super::project::ProjectError;

/// The local video a project works on. It is only referenced: never copied nor modified.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub path: PathBuf,
    /// Duration of the image, in seconds.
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
    index: u32,
    codec_type: Option<String>,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    duration: Option<String>,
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
    /// Pixels hidden on each side, present on the frame cropping only.
    #[serde(default)]
    crop_left: u32,
    #[serde(default)]
    crop_right: u32,
    #[serde(default)]
    crop_top: u32,
    #[serde(default)]
    crop_bottom: u32,
    /// In degrees, present on the display matrix only.
    rotation: Option<f64>,
}

impl Source {
    pub(super) fn is_found(&self) -> bool {
        self.path.is_file()
    }

    /// Width of the displayed image, compared with its height.
    pub(super) fn ratio(&self) -> f64 {
        f64::from(self.width) / f64::from(self.height)
    }

    /// Whether the 9:16 zone can move in the image. Some vertical videos are a fraction of a
    /// pixel wider than it: nothing can move.
    pub(super) fn is_wider_than_zone(&self) -> bool {
        f64::from(self.width) - f64::from(self.height) * ZONE_RATIO >= 1.0
    }
}

impl Stream {
    fn is(&self, kind: &str) -> bool {
        self.codec_type.as_deref() == Some(kind)
    }

    /// Width and height of the image as a player shows it: cropped, with square pixels,
    /// then rotated.
    fn displayed_size(&self) -> (u32, u32) {
        let pixel_ratio = self
            .sample_aspect_ratio
            .as_deref()
            .and_then(|ratio| read_ratio(ratio, ':'))
            .unwrap_or(1.0);
        let (mut width, mut height) = (self.width, self.height);
        for data in &self.side_data_list {
            width = width.saturating_sub(data.crop_left + data.crop_right);
            height = height.saturating_sub(data.crop_top + data.crop_bottom);
        }
        let width = (f64::from(width) * pixel_ratio).round() as u32;
        let rotation = self.side_data_list.iter().find_map(|data| data.rotation);
        let quarter_turns = (rotation.unwrap_or(0.0) / 90.0).round() as i32;
        if quarter_turns % 2 == 0 {
            (width, height)
        } else {
            (height, width)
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

    // A sound that lasts longer than the image does not count: clips are cut in the image.
    let duration: f64 = [&video.duration, &report.format.duration]
        .into_iter()
        .flatten()
        .find_map(|duration| duration.parse().ok())
        .ok_or(ProjectError::UnreadableVideo)?;

    if !media_tools::can_decode(ffprobe, path, video.index).await {
        return Err(ProjectError::UnreadableVideo);
    }
    let last_second = (duration - 1.0).max(0.0);
    if media_tools::is_cut_short(ffprobe, path, video.index, last_second).await {
        return Err(ProjectError::IncompleteVideo);
    }

    let (width, height) = video.displayed_size();
    Ok(Source {
        path: path.to_owned(),
        duration,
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
