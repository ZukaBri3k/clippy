//! The clips launched together. They are generated one after the other, and the failure of
//! one does not stop the others.

use std::time::Instant;

use serde::Serialize;
use tokio::sync::{Mutex, watch};

use super::clip::Clip;
use super::export::Export;
use super::generation::{GenerationError, Generator, Progress};
use super::measures::{BatchMeasure, ClipMeasure, Stopwatch};
use super::project::{Project, RenderSettings};

/// One generation of a clip.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Job {
    /// The clip as it was at the launch, whatever happened to it since.
    pub clip: Clip,
    /// The settings as they were at the launch.
    pub settings: RenderSettings,
    pub state: JobState,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum JobState {
    Waiting,
    Running {
        progress: Progress,
    },
    /// The export is verified and in its final place.
    Finished {
        export: Export,
    },
    /// `log` holds the technical details, to be read by a person.
    Failed {
        error: GenerationError,
        log: String,
    },
}

impl Job {
    fn is_active(&self) -> bool {
        matches!(self.state, JobState::Waiting | JobState::Running { .. })
    }
}

/// The last job of each clip launched since the engine was opened, in the order of the
/// launches.
pub(super) struct Queue {
    jobs: watch::Sender<Vec<Job>>,
    /// Held during a whole batch: the next one waits for its turn.
    turn: Mutex<()>,
}

impl Queue {
    pub(super) fn new() -> Self {
        Self {
            jobs: watch::Sender::new(Vec::new()),
            turn: Mutex::new(()),
        }
    }

    pub(super) fn jobs(&self) -> watch::Receiver<Vec<Job>> {
        self.jobs.subscribe()
    }

    /// Generates the clips at these positions of the list, from 0, and returns when all of
    /// them are over. `project` is a copy: changing the clips or the settings meanwhile has
    /// no effect here. `on_measured` is called at the end of each clip, before its job tells
    /// that it is over. A clip launched alone is not a batch.
    pub(super) async fn run(
        &self,
        generator: &Generator,
        project: &Project,
        positions: &[usize],
        on_measured: impl Fn(ClipMeasure, Option<BatchMeasure>),
    ) -> Result<(), GenerationError> {
        self.add(project, positions)?;
        let _turn = self.turn.lock().await;
        let start = Instant::now();
        let mut failed = 0;
        for (index, &position) in positions.iter().enumerate() {
            let clip = &project.clips[position];
            let stopwatch = Stopwatch::default();
            let on_progress = |progress| {
                stopwatch.follow(progress);
                self.set(clip, JobState::Running { progress });
            };
            let result = generator.run(project, position, on_progress).await;
            let measure = stopwatch.stop(&clip.id);
            failed += usize::from(result.is_err());
            let batch = (positions.len() > 1).then(|| BatchMeasure {
                launched: positions.len(),
                over: index + 1,
                failed,
                seconds: start.elapsed().as_secs_f64(),
            });
            on_measured(measure, batch);
            let state = match result {
                Ok(export) => JobState::Finished { export },
                Err(error) => JobState::Failed {
                    log: generator.describe(project, position, &error),
                    error,
                },
            };
            self.set(clip, state);
        }
        Ok(())
    }

    /// Adds every clip, or none if one of them is still in the queue.
    fn add(&self, project: &Project, positions: &[usize]) -> Result<(), GenerationError> {
        let clips = positions.iter().map(|position| &project.clips[*position]);
        let added = self.jobs.send_if_modified(|jobs| {
            let launched = |job: &Job| clips.clone().any(|clip| clip.id == job.clip.id);
            if jobs.iter().any(|job| job.is_active() && launched(job)) {
                return false;
            }
            jobs.retain(|job| !launched(job));
            jobs.extend(clips.clone().map(|clip| Job {
                clip: clip.clone(),
                settings: project.render_settings.clone(),
                state: JobState::Waiting,
            }));
            true
        });
        if added {
            Ok(())
        } else {
            Err(GenerationError::AlreadyLaunched)
        }
    }

    fn set(&self, clip: &Clip, state: JobState) {
        self.jobs.send_modify(|jobs| {
            if let Some(job) = jobs.iter_mut().find(|job| job.clip.id == clip.id) {
                job.state = state;
            }
        });
    }
}
