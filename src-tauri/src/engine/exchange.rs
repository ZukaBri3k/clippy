//! The JSON format used to exchange clips with an LLM or with someone else.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::clip::{Clip, ClipDraft, ClipField, ClipRule};
use super::project::ProjectError;

const VERSION: u32 = 1;

/// What becomes of the clips already in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportMode {
    Append,
    Replace,
}

/// One value of the imported text that breaks a rule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportError {
    /// Position of the clip in the imported list, from 1. `None` outside of the clips.
    pub clip: Option<usize>,
    pub field: ImportField,
    /// The value received. `None`, and not serialized, when the field is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    pub rule: ImportRule,
}

impl ImportError {
    fn new(
        clip: Option<usize>,
        field: ImportField,
        value: Option<&Value>,
        rule: ImportRule,
    ) -> Self {
        Self {
            clip,
            field,
            value: value.cloned(),
            rule,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportField {
    /// The whole text.
    Document,
    Version,
    Source,
    /// The list of clips.
    Clips,
    /// A whole element of the list.
    Clip,
    Title,
    Start,
    End,
}

/// What an imported value must respect.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImportRule {
    /// Be the version this application reads.
    KnownVersion {
        version: u32,
    },
    Text,
    List,
    Object,
    /// The rules shared with the clips entered by hand.
    #[serde(untagged)]
    Clip(ClipRule),
}

impl From<ClipRule> for ImportRule {
    fn from(rule: ClipRule) -> Self {
        Self::Clip(rule)
    }
}

impl From<ClipField> for ImportField {
    fn from(field: ClipField) -> Self {
        match field {
            ClipField::Start => Self::Start,
            ClipField::End => Self::End,
        }
    }
}

/// Only holds the fields of the format: the rest of the project stays private.
#[derive(Serialize)]
pub(super) struct ClipList<'a> {
    version: u32,
    clips: Vec<ListedClip<'a>>,
}

#[derive(Serialize)]
struct ListedClip<'a> {
    title: &'a str,
    start: f64,
    end: f64,
}

impl<'a> ClipList<'a> {
    pub(super) fn new(clips: &'a [Clip]) -> Self {
        let clips = clips.iter().map(|clip| ListedClip {
            title: &clip.title,
            start: clip.start,
            end: clip.end,
        });
        Self {
            version: VERSION,
            clips: clips.collect(),
        }
    }
}

/// Reads every clip, or returns all the errors at once.
pub(super) fn read(json: &str, source_duration: f64) -> Result<Vec<ClipDraft>, ProjectError> {
    // Some editors start their files with this invisible mark.
    let json = json.trim_start_matches('\u{feff}');
    let document = serde_json::from_str(json).map_err(|error| malformed(json, &error))?;

    let mut errors = Vec::new();
    let clips = read_document(&document, source_duration, &mut errors);
    if errors.is_empty() {
        Ok(clips)
    } else {
        Err(ProjectError::InvalidImport { errors })
    }
}

/// `serde_json` counts the columns in bytes, and a text editor in characters.
fn malformed(json: &str, error: &serde_json::Error) -> ProjectError {
    let line = json.split('\n').nth(error.line().saturating_sub(1));
    let column = line
        .unwrap_or_default()
        .char_indices()
        .take_while(|(index, _)| *index < error.column())
        .count();
    ProjectError::MalformedImport {
        line: error.line(),
        column,
    }
}

/// The clips returned are only meaningful when no error was added.
fn read_document(
    document: &Value,
    source_duration: f64,
    errors: &mut Vec<ImportError>,
) -> Vec<ClipDraft> {
    let mut refuse = |field, value, rule| errors.push(ImportError::new(None, field, value, rule));
    let Value::Object(fields) = document else {
        refuse(ImportField::Document, Some(document), ImportRule::Object);
        return Vec::new();
    };
    let version = fields.get("version");
    if version.is_some_and(|version| version.as_f64() != Some(f64::from(VERSION))) {
        refuse(
            ImportField::Version,
            version,
            ImportRule::KnownVersion { version: VERSION },
        );
    }
    let source = fields.get("source");
    if source.is_some_and(|source| !source.is_string()) {
        refuse(ImportField::Source, source, ImportRule::Text);
    }
    let clips = fields.get("clips");
    let Some(Value::Array(clips)) = clips else {
        refuse(ImportField::Clips, clips, ImportRule::List);
        return Vec::new();
    };
    clips
        .iter()
        .enumerate()
        .filter_map(|(index, clip)| read_clip(index + 1, clip, source_duration, errors))
        .collect()
}

fn read_clip(
    position: usize,
    clip: &Value,
    source_duration: f64,
    errors: &mut Vec<ImportError>,
) -> Option<ClipDraft> {
    let mut refuse =
        |field, value, rule| errors.push(ImportError::new(Some(position), field, value, rule));
    let Value::Object(fields) = clip else {
        refuse(ImportField::Clip, Some(clip), ImportRule::Object);
        return None;
    };
    let title = fields.get("title");
    if title.is_some_and(|title| !title.is_string()) {
        refuse(ImportField::Title, title, ImportRule::Text);
    }
    let draft = ClipDraft {
        title: title.and_then(Value::as_str).unwrap_or_default().to_owned(),
        start: seconds(fields, "start"),
        end: seconds(fields, "end"),
    };
    for error in draft.check(source_duration).err().unwrap_or_default() {
        let value = match error.field {
            ClipField::Start => fields.get("start"),
            ClipField::End => fields.get("end"),
        };
        refuse(error.field.into(), value, error.rule.into());
    }
    Some(draft)
}

/// What is not a number becomes one that the rules refuse.
fn seconds(fields: &Map<String, Value>, name: &str) -> f64 {
    fields.get(name).and_then(Value::as_f64).unwrap_or(f64::NAN)
}
