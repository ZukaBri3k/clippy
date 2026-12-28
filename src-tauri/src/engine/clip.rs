use serde::{Deserialize, Serialize};

/// The definition of one extract of the source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    /// Never changes, whatever happens to the title or to the position in the list.
    pub id: String,
    pub title: String,
    /// In seconds from the beginning of the source.
    pub start: f64,
    pub end: f64,
}

/// What the user enters to add or modify a clip.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ClipDraft {
    pub title: String,
    pub start: f64,
    pub end: f64,
}

/// One value that breaks a rule.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClipFieldError {
    pub field: ClipField,
    /// The value received.
    pub value: f64,
    pub rule: ClipRule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ClipField {
    Start,
    End,
}

/// What a value must respect.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ClipRule {
    /// Be a finite number.
    Number,
    /// Be zero or more.
    NotNegative,
    /// Be strictly greater than the start.
    AfterStart,
    /// Be at most the duration of the source.
    WithinSource { duration: f64 },
}

impl ClipDraft {
    /// Checks every field, so that all the errors are known at once.
    pub(super) fn check(&self, source_duration: f64) -> Result<(), Vec<ClipFieldError>> {
        let start_rule = if !self.start.is_finite() {
            Some(ClipRule::Number)
        } else if self.start < 0.0 {
            Some(ClipRule::NotNegative)
        } else {
            None
        };
        let end_rule = if !self.end.is_finite() {
            Some(ClipRule::Number)
        } else if self.start.is_finite() && self.end <= self.start {
            Some(ClipRule::AfterStart)
        } else if self.end > source_duration {
            Some(ClipRule::WithinSource {
                duration: source_duration,
            })
        } else {
            None
        };

        let errors: Vec<ClipFieldError> = [
            (ClipField::Start, self.start, start_rule),
            (ClipField::End, self.end, end_rule),
        ]
        .into_iter()
        .filter_map(|(field, value, rule)| {
            Some(ClipFieldError {
                field,
                value,
                rule: rule?,
            })
        })
        .collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// `default_title` replaces an empty title.
    pub(super) fn into_clip(self, id: String, default_title: String) -> Clip {
        let title = match self.title.trim() {
            "" => default_title,
            title => title.to_owned(),
        };
        Clip {
            id,
            title,
            start: self.start,
            end: self.end,
        }
    }
}
