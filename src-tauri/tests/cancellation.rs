//! Tests de l'annulation, de la relance et de la reprise, tous écrits à travers la façade
//! du moteur, avec le vrai FFmpeg.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use clippy_lib::engine::{Engine, GenerationError, Job, JobState, Progress};
use common::{
    Scene, add_manual_clip, create_project, draft, export, files, generate, ids, jobs, launch,
    manual, open_engine, set_position, status, three_clips,
};

/// Long enough to be stopped during its rendering.
fn generate_long_video(output: PathBuf) -> PathBuf {
    generate(
        "-f lavfi -i testsrc2=s=320x240:r=25:d=60 -c:v libx264 -preset ultrafast -pix_fmt yuv420p",
        output,
    )
}

/// A long clip between two short ones.
async fn long_second_clip() -> Scene {
    let scene = Scene::new(generate_long_video, 0.0, 0.5).await;
    let id = &scene.project.id;
    add_manual_clip(&scene.engine, id, draft("Long", 0.0, 60.0));
    let project = add_manual_clip(&scene.engine, id, draft("La fin", 1.0, 1.5));
    Scene { project, ..scene }
}

fn statuses(jobs: &[Job]) -> Vec<&'static str> {
    jobs.iter().map(status).collect()
}

/// Whether FFmpeg has begun to write the export of this job.
fn is_rendering(job: &Job) -> bool {
    matches!(job.state, JobState::Running { progress: Progress::Rendering { ratio } } if ratio > 0.0)
}

/// Whether a process works in this folder.
fn is_used(dir: &Path) -> bool {
    let search = Command::new("pgrep").arg("-f").arg(dir).output().unwrap();
    search.status.success()
}

/// Fails if a process still works in this folder, once it had the time to stop.
async fn assert_unused(dir: &Path) {
    for _ in 0..20 {
        if !is_used(dir) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("FFmpeg n'a pas été arrêté");
}

#[tokio::test]
async fn a_running_clip_is_cancelled_alone() {
    let scene = long_second_clip().await;
    let long = &scene.project.clips[1].id;
    let mut cancelled = false;

    launch(&scene, |jobs| {
        if !cancelled && is_rendering(&jobs[1]) {
            assert!(is_used(&scene.exports));
            cancelled = true;
            scene.engine.cancel_clip(long);
        }
    })
    .await;

    // The export that was finished stays, and the next clip is generated.
    let jobs = jobs(&scene);
    assert_eq!(statuses(&jobs), ["finished", "cancelled", "finished"]);
    assert_eq!(files(&scene.exports), ["001_le-but.mp4", "003_la-fin.mp4"]);
    assert!(export(&jobs[0]).path.exists());
    assert_unused(&scene.exports).await;
}

#[tokio::test]
async fn a_waiting_clip_is_cancelled_alone() {
    let scene = three_clips().await;
    let mut seen_running = false;

    launch(&scene, |jobs| {
        if status(&jobs[0]) == "running" {
            scene.engine.cancel_clip(&ids(&scene)[1]);
        }
        seen_running |= status(&jobs[1]) == "running";
    })
    .await;

    assert!(!seen_running);
    assert_eq!(
        statuses(&jobs(&scene)),
        ["finished", "cancelled", "finished"]
    );
    assert_eq!(files(&scene.exports), ["001_le-but.mp4", "003_le-but.mp4"]);
}

#[tokio::test]
async fn the_whole_batch_is_cancelled_and_the_finished_exports_stay() {
    let scene = long_second_clip().await;

    launch(&scene, |jobs| {
        if is_rendering(&jobs[1]) {
            scene.engine.cancel_all_clips();
        }
    })
    .await;

    assert_eq!(
        statuses(&jobs(&scene)),
        ["finished", "cancelled", "cancelled"]
    );
    assert_eq!(files(&scene.exports), ["001_le-but.mp4"]);
    assert_unused(&scene.exports).await;
    // Only what was completed is measured.
    let measures = scene.engine.measures(&scene.project.id).unwrap();
    assert_eq!(measures.clips.len(), 1);
    assert_eq!(measures.clips[0].clip_id, ids(&scene)[0]);
    let batch = measures.last_batch.unwrap();
    assert_eq!((batch.launched, batch.over, batch.failed), (3, 1, 0));

    // Nothing is left to cancel: what is over does not change.
    scene.engine.cancel_all_clips();
    scene.engine.cancel_clip(&ids(&scene)[0]);
    assert_eq!(status(&jobs(&scene)[0]), "finished");
}

#[tokio::test]
async fn deleting_a_project_stops_its_generation() {
    let scene = long_second_clip().await;
    let id = &scene.project.id;

    launch(&scene, |jobs| {
        if jobs.get(1).is_some_and(is_rendering) {
            scene.engine.delete_project(id).unwrap();
        }
    })
    .await;

    assert_eq!(jobs(&scene), []);
    assert_eq!(files(&scene.exports), ["001_le-but.mp4"]);
    assert_unused(&scene.exports).await;
    assert_eq!(scene.engine.projects().unwrap().projects, []);
}

#[tokio::test]
async fn a_clip_is_launched_again_with_the_current_settings_next_to_its_previous_export() {
    let scene = three_clips().await;
    let first = scene.generate(0).await.unwrap();
    let content = std::fs::read(&first.path).unwrap();
    set_position(&scene, 0, 0.0);

    let second = scene.generate(0).await.unwrap();

    assert_eq!(
        files(&scene.exports),
        ["001_le-but-2.mp4", "001_le-but.mp4"]
    );
    assert_eq!(std::fs::read(&first.path).unwrap(), content);
    assert_ne!(std::fs::read(&second.path).unwrap(), content);
    let jobs = jobs(&scene);
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].clip.framing, manual(0.0));
}

#[tokio::test]
async fn a_clip_cancelled_then_launched_again_during_the_batch_is_generated_once() {
    let scene = long_second_clip().await;
    let (engine, id) = (&scene.engine, &scene.project.id);
    let all = ids(&scene);
    let last = &all[2..];

    let relaunch = async {
        wait_for(engine, |jobs| is_rendering(&jobs[1])).await;
        engine.cancel_clip(&last[0]);
        set_position(&scene, 2, 0.0);
        let relaunched = engine.generate_clips(id, last);
        let (relaunched, ()) = tokio::join!(relaunched, async {
            wait_for(engine, |jobs| status(&jobs[2]) == "waiting").await;
            engine.cancel_clip(&all[1]);
        });
        relaunched.unwrap();
    };
    let (batch, ()) = tokio::join!(engine.generate_clips(id, &all), relaunch);

    batch.unwrap();
    let jobs = jobs(&scene);
    assert_eq!(statuses(&jobs), ["finished", "cancelled", "finished"]);
    assert_eq!(jobs[2].clip.framing, manual(0.0));
    assert_eq!(files(&scene.exports), ["001_le-but.mp4", "003_la-fin.mp4"]);
}

/// Returns once the jobs are as expected.
async fn wait_for(engine: &Engine, expected: impl Fn(&[Job]) -> bool) {
    let mut jobs = engine.jobs();
    jobs.wait_for(|jobs| !jobs.is_empty() && expected(jobs))
        .await
        .unwrap();
}

/// The engine of an application that is started again, with the last project open.
fn restart(scene: &Scene) -> Engine {
    let engine = open_engine(&scene.exports.with_file_name("data"));
    let project = engine.last_project().unwrap().unwrap();
    assert_eq!(
        (project.id, project.clips),
        (scene.project.id.clone(), scene.project.clips.clone())
    );
    engine
}

fn is_interrupted(job: &Job) -> bool {
    matches!(&job.state, JobState::Failed { error: GenerationError::Interrupted, log } if !log.is_empty())
}

#[tokio::test]
async fn closing_the_application_stops_ffmpeg_and_interrupts_the_batch() {
    let scene = long_second_clip().await;
    let all = ids(&scene);

    let (batch, ()) = tokio::join!(
        scene.engine.generate_clips(&scene.project.id, &all),
        async {
            wait_for(&scene.engine, |jobs| is_rendering(&jobs[1])).await;
            scene.engine.interrupt_generation().await;
            // Nothing is left to do: the application can be closed.
            assert_eq!(files(&scene.exports), ["001_le-but.mp4"]);
        }
    );

    batch.unwrap();
    assert_unused(&scene.exports).await;
    // A launch that was still being checked must not start anything either.
    let late = scene.engine.generate_clips(&scene.project.id, &all[2..]);
    assert_eq!(late.await, Err(GenerationError::Interrupted));
    let engine = restart(&scene);
    let jobs = engine.jobs().borrow().clone();
    assert_eq!(statuses(&jobs), ["finished", "failed", "failed"]);
    assert!(jobs[1..].iter().all(is_interrupted), "{jobs:?}");
}

/// Launches all the clips, then leaves everything as it is during the second one, like an
/// application that is killed.
async fn crash(scene: &Scene) {
    let all = ids(scene);
    let mut batch = Box::pin(scene.engine.generate_clips(&scene.project.id, &all));
    tokio::select! {
        result = &mut batch => panic!("{result:?}"),
        () = wait_for(&scene.engine, |jobs| is_rendering(&jobs[1])) => {}
    }
    // Neither its tools nor its files are cleaned up.
    std::mem::forget(batch);
    let mut kill = Command::new("pkill");
    kill.args(["-9", "-f"]).arg(&scene.exports);
    assert!(kill.status().unwrap().success());
}

#[tokio::test]
async fn a_batch_interrupted_by_a_crash_is_reported_and_can_be_launched_again() {
    let scene = long_second_clip().await;
    crash(&scene).await;
    let left = files(&scene.exports);
    assert_eq!(left.len(), 2, "{left:?}");
    // Belongs to someone else, or to another project that uses the same folder.
    std::fs::create_dir(scene.exports.join(".clippy-autre")).unwrap();

    let engine = restart(&scene);

    assert_eq!(files(&scene.exports), [".clippy-autre", "001_le-but.mp4"]);
    let jobs = engine.jobs().borrow().clone();
    assert_eq!(statuses(&jobs), ["finished", "failed", "failed"]);
    assert!(jobs[1..].iter().all(is_interrupted), "{jobs:?}");
    // The export that was finished is still known.
    assert_eq!(export(&jobs[0]).path, scene.exports.join("001_le-but.mp4"));

    let last = &ids(&scene)[2..];
    engine
        .generate_clips(&scene.project.id, last)
        .await
        .unwrap();

    let jobs = restart(&scene).jobs().borrow().clone();
    assert_eq!(statuses(&jobs), ["finished", "failed", "finished"]);
    assert!(is_interrupted(&jobs[1]), "{jobs:?}");
    assert!(export(&jobs[2]).path.exists());
}

#[tokio::test]
async fn a_cancelled_clip_is_still_cancelled_after_a_restart() {
    let scene = three_clips().await;

    launch(&scene, |_| scene.engine.cancel_all_clips()).await;

    let jobs = restart(&scene).jobs().borrow().clone();
    assert_eq!(statuses(&jobs), ["cancelled", "cancelled", "cancelled"]);
}

#[tokio::test]
async fn opening_projects_during_a_batch_does_not_interrupt_it() {
    let scene = long_second_clip().await;
    let (engine, id) = (&scene.engine, &scene.project.id);
    let dir = scene.exports.with_file_name("other");
    std::fs::create_dir(&dir).unwrap();
    let other = create_project(engine, &dir).await;
    let mut opened = false;

    launch(&scene, |jobs| {
        if !opened && is_rendering(&jobs[1]) {
            opened = true;
            engine.open_project(&other).unwrap();
            engine.open_project(id).unwrap();
            assert_eq!(statuses(&engine.jobs().borrow())[1], "running");
            // Its temporary folder is still there.
            assert_eq!(files(&scene.exports).len(), 2);
            engine.cancel_clip(&jobs[1].clip.id);
        }
    })
    .await;

    assert!(opened);
    assert_eq!(
        statuses(&jobs(&scene)),
        ["finished", "cancelled", "finished"]
    );
}

#[tokio::test]
async fn the_jobs_that_cannot_be_read_do_not_prevent_the_project_from_opening() {
    let scene = three_clips().await;
    launch(&scene, |_| {}).await;
    let file = format!("data/projects/{}.json", scene.project.id);
    let file = scene.exports.with_file_name(file);
    let text = std::fs::read_to_string(&file).unwrap();
    // For instance a state that only a later version knows.
    let changed = text.replacen("\"finished\"", "\"paused\"", 1);
    assert_ne!(changed, text);
    std::fs::write(&file, changed).unwrap();

    let jobs = restart(&scene).jobs().borrow().clone();

    assert_eq!(statuses(&jobs), ["finished", "finished"]);
}
