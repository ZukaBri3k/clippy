//! How long the generations take, to be compared with a manual edit. The time spent waiting
//! in the queue is never counted.

use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::generation::Progress;

/// What is known about the generations of a project. It is saved with it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Measures {
    /// The last generation of each clip, whether it succeeded or not. A generation that was
    /// stopped is not measured.
    pub clips: Vec<ClipMeasure>,
    /// The last time several clips were launched together. Launching a single clip again does
    /// not replace it.
    pub last_batch: Option<BatchMeasure>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipMeasure {
    pub clip_id: String,
    /// The whole generation, from its first step to its end.
    pub seconds: f64,
    /// In the order they were done. A failed generation stops at the step that failed.
    pub steps: Vec<StepMeasure>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepMeasure {
    pub step: Step,
    pub seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Preparation,
    Analysis,
    Transcription,
    Rendering,
    Verification,
}

/// Clips launched together. It is saved after each of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BatchMeasure {
    pub launched: usize,
    /// The clips that are over, including the failed ones but not the cancelled ones. Fewer
    /// than `launched` when the batch is in progress, or was cancelled or interrupted.
    pub over: usize,
    pub failed: usize,
    /// From the beginning of the first clip to the end of the last one that is over.
    pub seconds: f64,
}

impl Measures {
    pub(super) fn forget(&mut self, clip_id: &str) {
        self.clips.retain(|clip| clip.clip_id != clip_id);
    }
}

/// Measures one generation from what it tells about its progress.
#[derive(Default)]
pub(super) struct Stopwatch {
    /// When each step began.
    steps: Mutex<Vec<(Step, Instant)>>,
}

impl Stopwatch {
    /// Called as often as needed during a step: only the first time counts.
    pub(super) fn follow(&self, progress: Progress) {
        let step = match progress {
            Progress::Preparation => Step::Preparation,
            Progress::Analysis { .. } => Step::Analysis,
            Progress::Transcription => Step::Transcription,
            Progress::Rendering { .. } => Step::Rendering,
            Progress::Verification => Step::Verification,
        };
        let mut steps = self.steps.lock().unwrap();
        if steps.last().is_none_or(|(last, _)| *last != step) {
            steps.push((step, Instant::now()));
        }
    }

    /// Ends the last step.
    pub(super) fn stop(self, clip_id: &str) -> ClipMeasure {
        let end = Instant::now();
        let steps = self.steps.into_inner().unwrap();
        // Each step lasts until the next one.
        let ends = steps.iter().skip(1).map(|(_, start)| *start).chain([end]);
        let measures = steps.iter().zip(ends).map(|((step, start), end)| {
            let seconds = (end - *start).as_secs_f64();
            StepMeasure {
                step: *step,
                seconds,
            }
        });
        ClipMeasure {
            clip_id: clip_id.to_owned(),
            seconds: steps
                .first()
                .map_or(0.0, |(_, start)| (end - *start).as_secs_f64()),
            steps: measures.collect(),
        }
    }
}
