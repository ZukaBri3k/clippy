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

impl Clip {
    /// Checks the rules again: the source may have changed since the clip was saved.
    pub(super) fn check(&self, source_duration: f64) -> Result<(), Vec<ClipFieldError>> {
        let draft = ClipDraft {
            title: self.title.clone(),
            start: self.start,
            end: self.end,
        };
        draft.check(source_duration)
    }
}

impl ClipDraft {
    /// Checks every rule, so that all the errors are known at once.
    pub(super) fn check(&self, source_duration: f64) -> Result<(), Vec<ClipFieldError>> {
        let Self { start, end, .. } = *self;
        let within_source = ClipRule::WithinSource {
            duration: source_duration,
        };
        let errors: Vec<ClipFieldError> = [
            (ClipField::Start, start, ClipRule::Number, start.is_finite()),
            (
                ClipField::Start,
                start,
                ClipRule::NotNegative,
                !start.is_finite() || start >= 0.0,
            ),
            (ClipField::End, end, ClipRule::Number, end.is_finite()),
            // Not implied by the next rule when the start itself is refused.
            (
                ClipField::End,
                end,
                ClipRule::NotNegative,
                !end.is_finite() || end >= 0.0,
            ),
            (
                ClipField::End,
                end,
                ClipRule::AfterStart,
                !start.is_finite() || !end.is_finite() || end > start,
            ),
            (
                ClipField::End,
                end,
                within_source,
                !end.is_finite() || end <= source_duration,
            ),
        ]
        .into_iter()
        .filter(|(.., respected)| !respected)
        .map(|(field, value, rule, _)| ClipFieldError { field, value, rule })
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
