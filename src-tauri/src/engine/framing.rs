//! Which part of the image the export of a clip keeps.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::framing_correction::FramingCorrection;
use super::gaming::GamingSettings;
use super::source::Source;

const CENTRED: f64 = 0.5;

/// Width of the zone that is kept, compared with its height.
pub(super) const ZONE_RATIO: f64 = 9.0 / 16.0;

/// The framing of one clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Framing {
    pub mode: FramingMode,
    /// Where the 9:16 zone that is kept stands in the image, from 0 (left) to 1 (right).
    pub position: f64,
    /// In automatic, whether two people are shown one above the other while they are both in the
    /// image. A manual framing keeps this choice without using it.
    #[serde(default)]
    pub split_screen: bool,
    /// What replaces the result of an automatic framing in some parts of the clip. A manual
    /// framing keeps them without using them.
    #[serde(default)]
    pub corrections: Vec<FramingCorrection>,
    /// In automatic, whether a player is shown above the game. A manual framing keeps this
    /// choice without using it.
    #[serde(default)]
    pub gaming: GamingSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FramingMode {
    /// The zone stays at the position chosen by the user.
    Manual,
    /// The zone shows the person who speaks. It stays at the position chosen by the user in the
    /// shots without any face.
    Automatic,
}

impl Framing {
    /// The one of a new clip: automatic, unless the zone cannot move in the source.
    pub(super) fn new(source: &Source) -> Self {
        let mode = if source.is_wider_than_zone() {
            FramingMode::Automatic
        } else {
            FramingMode::Manual
        };
        Self {
            mode,
            position: CENTRED,
            split_screen: false,
            corrections: Vec::new(),
            gaming: GamingSettings::default(),
        }
    }

    /// Whether the zone depends on the faces found in this source.
    pub(super) fn needs_analysis(&self, source: &Source) -> bool {
        self.mode == FramingMode::Automatic && source.is_wider_than_zone()
    }

    /// Beyond its limits, the zone stops at the edge of the image.
    pub(super) fn within_image(self) -> Self {
        Self {
            position: self.position.clamp(0.0, 1.0),
            ..self
        }
    }
}

/// Converts the content of a project file saved when the split screen was a mode of its own,
/// during its trial: it is now an option of the automatic mode.
pub(super) fn migrate_split_mode(file: &mut Value) {
    let clips = file.pointer_mut("/project/clips");
    let clips = clips.and_then(Value::as_array_mut).into_iter().flatten();
    for clip in clips {
        convert_split_mode(clip);
    }
    let jobs = file.get_mut("jobs").and_then(Value::as_array_mut);
    for job in jobs.into_iter().flatten() {
        if let Some(clip) = job.get_mut("clip") {
            convert_split_mode(clip);
        }
    }
}

fn convert_split_mode(clip: &mut Value) {
    if let Some(framing) = clip.get_mut("framing")
        && framing["mode"] == "split"
    {
        framing["mode"] = json!(FramingMode::Automatic);
        framing["splitScreen"] = json!(true);
    }
}

/// Converts the content of a project file saved when the framing was a setting of the whole
/// project: each clip receives it. The clip of a job receives the framing of its launch, so
/// that an export that is up to date stays so.
pub(super) fn migrate_project_framing(file: &mut Value) {
    if let Some(project) = file.get_mut("project") {
        let framing = saved_framing(project.get("renderSettings"));
        let clips = project.get_mut("clips").and_then(Value::as_array_mut);
        for clip in clips.into_iter().flatten() {
            give(clip, &framing);
        }
    }
    let jobs = file.get_mut("jobs").and_then(Value::as_array_mut);
    for job in jobs.into_iter().flatten() {
        let framing = saved_framing(job.get("settings"));
        if let Some(clip) = job.get_mut("clip") {
            give(clip, &framing);
        }
    }
}

/// The oldest projects have no framing at all: their exports are centred.
fn saved_framing(settings: Option<&Value>) -> Value {
    let position = settings.and_then(|settings| settings.get("framing"));
    json!({
        "mode": FramingMode::Manual,
        "position": position.cloned().unwrap_or(json!(CENTRED)),
    })
}

fn give(clip: &mut Value, framing: &Value) {
    if let Value::Object(clip) = clip {
        clip.entry("framing").or_insert_with(|| framing.clone());
    }
}
