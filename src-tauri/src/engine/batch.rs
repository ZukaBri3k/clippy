//! The clips launched together. They are generated one after the other, and the failure of
//! one does not stop the others.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, watch};
use uuid::Uuid;

use super::clip::Clip;
use super::export::Export;
use super::generation::{GenerationError, Generator, Progress};
use super::measures::{BatchMeasure, ClipMeasure, Stopwatch};
use super::project::{Project, ProjectError, RenderSettings};

/// One generation of a clip. It is saved with its project, including its error: renaming a
/// variant or a field makes the application forget the jobs saved before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    /// Two generations of the same clip are two jobs.
    pub id: Uuid,
    pub project_id: String,
    /// The clip as it was at the launch, whatever happened to it since.
    pub clip: Clip,
    /// The settings as they were at the launch.
    pub settings: RenderSettings,
    /// The transcript that the project had at the launch. Unknown in the jobs saved before
    /// the transcripts.
    #[serde(rename = "transcriptId", default)]
    pub transcript_id: Option<String>,
    pub state: JobState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// The user stopped it.
    Cancelled,
}

impl JobState {
    fn interrupted(job: &Job) -> Self {
        let Clip {
            title, start, end, ..
        } = &job.clip;
        Self::Failed {
            error: GenerationError::Interrupted,
            log: format!(
                "Clip : {title}\nDe {start} s à {end} s\n\n\
                 L'application a été fermée avant la fin de ce clip."
            ),
        }
    }
}

/// Saves the new state of some jobs.
pub(super) trait Record: Fn(&[Job]) -> Result<(), ProjectError> {}
impl<F: Fn(&[Job]) -> Result<(), ProjectError>> Record for F {}

impl Job {
    pub(super) fn is_active(&self) -> bool {
        matches!(self.state, JobState::Waiting | JobState::Running { .. })
    }
}

/// The last job of each clip of the projects opened since the engine was, in the order of
/// the launches.
pub(super) struct Queue {
    jobs: watch::Sender<Vec<Job>>,
    /// Held during a whole batch: the next one waits for its turn.
    turn: Mutex<()>,
    /// The application is being closed: nothing can be launched any more.
    closed: AtomicBool,
}

impl Queue {
    pub(super) fn new() -> Self {
        Self {
            jobs: watch::Sender::new(Vec::new()),
            turn: Mutex::new(()),
            closed: AtomicBool::new(false),
        }
    }

    pub(super) fn jobs(&self) -> watch::Receiver<Vec<Job>> {
        self.jobs.subscribe()
    }

    /// Generates the clips at these positions of the list, from 0, and returns when all of
    /// them are over. `project` is a copy: changing the clips or the settings meanwhile has
    /// no effect here.
    ///
    /// The jobs are recorded when they are launched and when they are over. Those that are
    /// still waiting in the record of a closed application were interrupted.
    ///
    /// `on_measured` is called at the end of each clip, before its job tells that it is
    /// over, unless the clip was stopped. A clip launched alone is not a batch.
    pub(super) async fn run(
        &self,
        generator: &Generator,
        project: &Project,
        positions: &[usize],
        record: impl Record,
        on_measured: impl Fn(ClipMeasure, Option<BatchMeasure>),
    ) -> Result<(), GenerationError> {
        let ids = self.add(project, positions, &record)?;
        let _turn = self.turn.lock().await;
        let start = Instant::now();
        let mut over = 0;
        let mut failed = 0;
        for (&position, id) in positions.iter().zip(ids) {
            let stopwatch = Stopwatch::default();
            let on_progress = |progress| {
                stopwatch.follow(progress);
                self.progress(id, progress);
            };
            let result = tokio::select! {
                biased;
                // Dropping a generation stops its tools, then deletes its files.
                () = self.until_over(id) => continue,
                result = generator.run(id, project, position, on_progress) => result,
            };
            let measure = stopwatch.stop(&project.clips[position].id);
            over += 1;
            failed += usize::from(result.is_err());
            let batch = (positions.len() > 1).then(|| BatchMeasure {
                launched: positions.len(),
                over,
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
            self.finish(id, state, &record);
        }
        Ok(())
    }

    /// Cancels the jobs that are selected and not over yet.
    pub(super) fn cancel(&self, selected: impl Fn(&Job) -> bool, record: impl Record) {
        self.stop(selected, |_| JobState::Cancelled, record);
    }

    /// Stops the jobs of a project that was deleted, and forgets them.
    pub(super) fn forget_project(&self, project_id: &str) {
        self.jobs.send_if_modified(|jobs| {
            let known = jobs.len();
            jobs.retain(|job| job.project_id != project_id);
            jobs.len() < known
        });
    }

    /// Interrupts every job and refuses the next ones. Returns once the tools are stopped
    /// and their files deleted.
    pub(super) async fn interrupt(&self, record: impl Record) {
        // Before the jobs are stopped, so that none can be added after them.
        self.closed.store(true, Ordering::SeqCst);
        self.stop(|_| true, JobState::interrupted, record);
        // The batches that were waiting for their turn are over at once.
        let _turn = self.turn.lock().await;
    }

    fn stop(
        &self,
        selected: impl Fn(&Job) -> bool,
        state: impl Fn(&Job) -> JobState,
        record: impl Record,
    ) {
        self.jobs.send_if_modified(|jobs| {
            let mut stopped = Vec::new();
            for job in jobs {
                if job.is_active() && selected(job) {
                    job.state = state(job);
                    stopped.push(job.clone());
                }
            }
            if stopped.is_empty() {
                return false;
            }
            // Without a record, they are reported as interrupted at the next start.
            let _ = record(&stopped);
            true
        });
    }

    /// Adds the recorded jobs of a project that has just been opened, unless something more
    /// recent is known. Those that were not over have been interrupted. Returns all the
    /// jobs that this application is not generating.
    pub(super) fn restore(&self, project: &Project, recorded: Vec<Job>) -> Vec<Job> {
        let mut over = Vec::new();
        self.jobs.send_if_modified(|jobs| {
            let known = jobs.len();
            for mut job in recorded {
                if jobs
                    .iter()
                    .any(|other| other.id == job.id && other.is_active())
                {
                    continue;
                }
                if job.is_active() {
                    job.state = JobState::interrupted(&job);
                }
                over.push(job.clone());
                let is_last = !jobs.iter().any(|other| other.clip.id == job.clip.id);
                if is_last && project.clip_index(&job.clip.id).is_ok() {
                    jobs.push(job);
                }
            }
            jobs.len() > known
        });
        over
    }

    /// Returns once this job is over, or replaced by another one.
    async fn until_over(&self, id: Uuid) {
        let active = |job: &Job| job.id == id && job.is_active();
        let mut jobs = self.jobs.subscribe();
        // Only fails when the queue is gone.
        let _ = jobs.wait_for(|jobs| !jobs.iter().any(active)).await;
    }

    /// Adds every clip, or none if one of them is still in the queue. Returns the
    /// identifiers of the jobs.
    fn add(
        &self,
        project: &Project,
        positions: &[usize],
        record: &impl Record,
    ) -> Result<Vec<Uuid>, GenerationError> {
        let clips = positions.iter().map(|position| &project.clips[*position]);
        let added: Vec<Job> = clips
            .clone()
            .map(|clip| Job {
                id: Uuid::new_v4(),
                project_id: project.id.clone(),
                clip: clip.clone(),
                settings: project.render_settings.clone(),
                transcript_id: project.transcript.as_ref().map(|used| used.id.clone()),
                state: JobState::Waiting,
            })
            .collect();
        let ids = added.iter().map(|job| job.id).collect();
        let mut result = Ok(ids);
        self.jobs.send_if_modified(|jobs| {
            if self.closed.load(Ordering::SeqCst) {
                result = Err(GenerationError::Interrupted);
                return false;
            }
            let launched = |job: &Job| clips.clone().any(|clip| clip.id == job.clip.id);
            if jobs.iter().any(|job| job.is_active() && launched(job)) {
                result = Err(GenerationError::AlreadyLaunched);
                return false;
            }
            if let Err(error) = record(&added) {
                result = Err(error.into());
                return false;
            }
            jobs.retain(|job| !launched(job));
            jobs.extend(added);
            true
        });
        result
    }

    fn progress(&self, id: Uuid, progress: Progress) {
        self.jobs.send_if_modified(|jobs| {
            let running = jobs.iter_mut().find(|job| job.id == id && job.is_active());
            let Some(job) = running else {
                return false;
            };
            job.state = JobState::Running { progress };
            true
        });
    }

    fn finish(&self, id: Uuid, state: JobState, record: &impl Record) {
        self.jobs.send_if_modified(|jobs| {
            let Some(job) = jobs.iter_mut().find(|job| job.id == id) else {
                return false;
            };
            // An export can be placed just when its job is cancelled: it must be known.
            if !job.is_active() && !matches!(state, JobState::Finished { .. }) {
                return false;
            }
            job.state = state;
            // Without a record, it is reported as interrupted at the next start.
            let _ = record(std::slice::from_ref(job));
            true
        });
    }
}
