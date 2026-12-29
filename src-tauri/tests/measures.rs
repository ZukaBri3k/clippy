//! Tests des temps de génération, tous écrits à travers la façade du moteur, avec le vrai
//! FFmpeg et une transcription dont la durée est connue.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use clippy_lib::engine::{
    ClipMeasure, Engine, ImportMode, JobState, Language, Measures, Project, Step, SubtitleSettings,
    SubtitleStyle, Transcriber, Transcription, Word,
};
use common::{add_manual_clip, draft, generate_video, open_engine};
use tempfile::TempDir;

/// How long each transcription takes.
const TRANSCRIPTION: Duration = Duration::from_millis(1200);

/// Takes a known time, then finds one word or fails.
struct Slow {
    fails: bool,
}

impl Transcriber for Slow {
    fn transcribe<'a>(&'a self, _: &'a Path, _: Language) -> Transcription<'a> {
        Box::pin(async {
            tokio::time::sleep(TRANSCRIPTION).await;
            if self.fails {
                return Err("mémoire insuffisante".to_owned());
            }
            Ok(vec![Word {
                text: "Bonjour".to_owned(),
                start: 0.0,
                end: 0.3,
            }])
        })
    }
}

/// A project with subtitles and two clips of half a second.
struct Scene {
    engine: Engine,
    project: Project,
    dir: TempDir,
}

impl Scene {
    async fn new(fails: bool) -> Self {
        let dir = TempDir::new().unwrap();
        let engine = open_engine(&dir.path().join("data")).with_transcriber(Slow { fails });
        let video = generate_video(dir.path().join("video.mp4"));
        let exports = dir.path().join("exports");
        std::fs::create_dir(&exports).unwrap();
        let id = engine.create_project(&video).await.unwrap().id;
        engine.set_destination(&id, &exports).unwrap();
        add_manual_clip(&engine, &id, draft("Un", 0.0, 0.5));
        add_manual_clip(&engine, &id, draft("Deux", 0.5, 1.0));
        let project = set_subtitles(&engine, &id, true);
        Self {
            engine,
            project,
            dir,
        }
    }

    /// The identifiers of the two clips.
    fn ids(&self) -> Vec<String> {
        let clips = self.project.clips.iter();
        clips.map(|clip| clip.id.clone()).collect()
    }

    async fn generate(&self, clip_ids: &[String]) {
        let launched = self.engine.generate_clips(&self.project.id, clip_ids);
        launched.await.unwrap();
    }

    fn measures(&self) -> Measures {
        self.engine.measures(&self.project.id).unwrap()
    }
}

fn set_subtitles(engine: &Engine, project_id: &str, enabled: bool) -> Project {
    let subtitles = SubtitleSettings {
        style: SubtitleStyle::WordGroups,
        enabled,
        language: Language::French,
        ..SubtitleSettings::default()
    };
    engine.set_subtitles(project_id, subtitles).unwrap()
}

fn steps(clip: &ClipMeasure) -> Vec<Step> {
    clip.steps.iter().map(|measure| measure.step).collect()
}

/// The steps follow each other: together, they last as long as the whole generation.
fn assert_consistent(clip: &ClipMeasure) {
    assert!(clip.steps.iter().all(|step| step.seconds >= 0.0));
    let sum: f64 = clip.steps.iter().map(|step| step.seconds).sum();
    assert!((sum - clip.seconds).abs() < 1e-6, "{clip:?}");
}

#[tokio::test]
async fn each_generation_is_measured_step_by_step() {
    let scene = Scene::new(false).await;
    assert_eq!(scene.measures(), Measures::default());

    scene.generate(&scene.ids()).await;

    let measures = scene.measures();
    let measured: Vec<_> = measures.clips.iter().map(|clip| &clip.clip_id).collect();
    assert_eq!(measured, scene.ids().iter().collect::<Vec<_>>());
    for clip in &measures.clips {
        assert_eq!(
            steps(clip),
            [
                Step::Preparation,
                Step::Transcription,
                Step::Rendering,
                Step::Verification
            ]
        );
        assert_consistent(clip);
        assert!(clip.steps[1].seconds >= TRANSCRIPTION.as_secs_f64());
        // FFmpeg and FFprobe cannot even start in no time.
        assert!(clip.steps[2].seconds > 0.0 && clip.steps[3].seconds > 0.0);
    }
}

#[tokio::test]
async fn the_time_spent_in_the_queue_is_not_counted() {
    let scene = Scene::new(false).await;
    let ids = scene.ids();

    let start = Instant::now();
    scene.generate(&ids).await;
    let elapsed = start.elapsed().as_secs_f64();

    // The second clip waited for the first one: counting it would exceed the batch.
    let measures = scene.measures();
    let sum: f64 = measures.clips.iter().map(|clip| clip.seconds).sum();
    let batch = measures.last_batch.unwrap();
    assert_eq!((batch.launched, batch.over, batch.failed), (2, 2, 0));
    assert!(sum <= batch.seconds, "{sum} {batch:?}");
    assert!(batch.seconds <= elapsed, "{batch:?} {elapsed}");

    // Nor is the time a whole batch waits for the previous one.
    let third = draft("Trois", 1.0, 1.5);
    let project = add_manual_clip(&scene.engine, &scene.project.id, third);
    let others = [ids[1].clone(), project.clips[2].id.clone()];
    let start = Instant::now();
    tokio::join!(scene.generate(&ids[..1]), scene.generate(&others));
    let elapsed = start.elapsed().as_secs_f64();

    let measures = scene.measures();
    let batch = measures.last_batch.unwrap();
    assert_eq!(batch.over, 2);
    let alone = measures.clips.iter().find(|clip| clip.clip_id == ids[0]);
    assert!(alone.unwrap().seconds + batch.seconds <= elapsed);
}

#[tokio::test]
async fn a_failed_generation_is_measured_until_the_step_that_failed() {
    let scene = Scene::new(true).await;

    scene.generate(&scene.ids()).await;

    let measures = scene.measures();
    assert_eq!(measures.clips.len(), 2);
    for clip in &measures.clips {
        assert_eq!(steps(clip), [Step::Preparation, Step::Transcription]);
        assert_consistent(clip);
    }
    let batch = measures.last_batch.unwrap();
    assert_eq!((batch.over, batch.failed), (2, 2));
}

#[tokio::test]
async fn the_measures_are_kept_with_the_project_until_the_next_generation() {
    let scene = Scene::new(false).await;
    let id = &scene.project.id;
    let ids = scene.ids();
    scene.generate(&ids).await;
    let first = scene.measures();
    let after_restart = open_engine(&scene.dir.path().join("data"));
    assert_eq!(after_restart.measures(id), Ok(first.clone()));

    // Only the clip launched again has a new measure. Without subtitles, it has one step less.
    set_subtitles(&scene.engine, id, false);
    scene.generate(&ids[..1]).await;

    let second = scene.measures();
    let of = |measures: &Measures, id: &str| {
        let mut clips = measures.clips.iter();
        clips.find(|clip| clip.clip_id == id).cloned().unwrap()
    };
    assert_eq!(second.clips.len(), 2);
    assert_eq!(of(&second, &ids[1]), of(&first, &ids[1]));
    assert_eq!(
        steps(&of(&second, &ids[0])),
        [Step::Preparation, Step::Rendering, Step::Verification]
    );
    // A clip launched alone does not hide the total of the batch.
    assert_eq!(second.last_batch, first.last_batch);
}

#[tokio::test]
async fn the_measure_is_known_as_soon_as_the_clip_is_over() {
    let scene = Scene::new(false).await;
    let ids = scene.ids();
    let mut jobs = scene.engine.jobs();
    let mut seen = 0;

    let follow = async {
        loop {
            jobs.changed().await.unwrap();
            let current = jobs.borrow_and_update().clone();
            let over = |state: &JobState| matches!(state, JobState::Finished { .. });
            let finished = current.iter().filter(|job| over(&job.state)).count();
            let measures = scene.measures();
            assert!(measures.clips.len() >= finished);
            // A batch interrupted now would not look complete.
            if let Some(batch) = measures.last_batch {
                assert_eq!((batch.launched, batch.over), (2, measures.clips.len()));
            }
            seen = finished;
            if finished == 2 {
                return;
            }
        }
    };
    tokio::join!(scene.generate(&ids), follow);
    assert_eq!(seen, 2);
}

#[tokio::test]
async fn a_removed_clip_leaves_no_measure() {
    let scene = Scene::new(false).await;
    let id = &scene.project.id;
    let ids = scene.ids();

    // The second clip is removed while it is waiting: it is generated all the same.
    let mut jobs = scene.engine.jobs();
    let remove = async {
        jobs.changed().await.unwrap();
        scene.engine.delete_clip(id, &ids[1]).unwrap();
    };
    tokio::join!(scene.generate(&ids), remove);

    let measures = scene.measures();
    assert_eq!(measures.clips.len(), 1);
    assert_eq!(measures.clips[0].clip_id, ids[0]);
    assert_eq!(measures.last_batch.unwrap().over, 2);

    scene.engine.delete_clip(id, &ids[0]).unwrap();
    assert_eq!(scene.measures().clips, []);

    // The clips of a list that is replaced are removed too.
    let project = add_manual_clip(&scene.engine, id, draft("Trois", 0.0, 0.5));
    scene.generate(&[project.clips[0].id.clone()]).await;
    assert_eq!(scene.measures().clips.len(), 1);
    let list = r#"{"clips": [{"start": 0, "end": 1}]}"#;
    let replace = ImportMode::Replace;
    scene.engine.import_clips(id, list, replace).unwrap();
    assert_eq!(scene.measures().clips, []);
}
