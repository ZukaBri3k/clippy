//! Which part of the image the export of a clip keeps.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::source::Source;

const CENTRED: f64 = 0.5;

/// Width of the zone that is kept, compared with its height.
pub(super) const ZONE_RATIO: f64 = 9.0 / 16.0;

/// The framing of one clip.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Framing {
    pub mode: FramingMode,
    /// Where the 9:16 zone that is kept stands in the image, from 0 (left) to 1 (right).
    pub position: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FramingMode {
    /// The zone stays at the position chosen by the user.
    Manual,
    /// The zone shows the person who speaks. It stays at the position chosen by the user in the
    /// shots without any face.
    Automatic,
    /// Two people are shown one above the other while they are both in the image. The rest is
    /// like the automatic mode.
    Split,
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
        }
    }

    /// Beyond its limits, the zone stops at the edge of the image.
    pub(super) fn within_image(self) -> Self {
        Self {
            position: self.position.clamp(0.0, 1.0),
            ..self
        }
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
