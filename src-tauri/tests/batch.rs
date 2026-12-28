//! Tests des lots de clips, tous écrits à travers la façade du moteur, avec le vrai FFmpeg.

mod common;

use std::path::PathBuf;

use clippy_lib::engine::{
    ClipField, ClipFieldError, ClipRule, Engine, Export, GenerationError, Job, JobState, Progress,
    RefusedClip, SearchPaths,
};
use common::{Scene, draft, files, find_tool, generate, generate_video};

/// A project with three clips that have the same title.
async fn three_clips() -> Scene {
    let scene = Scene::new(generate_video, 0.0, 0.5).await;
    let id = &scene.project.id;
    scene
        .engine
        .add_clip(id, draft("Le but", 0.5, 1.0))
        .unwrap();
    let project = scene
        .engine
        .add_clip(id, draft("Le but", 1.0, 1.5))
        .unwrap();
    Scene { project, ..scene }
}

fn ids(scene: &Scene) -> Vec<String> {
    let clips = scene.project.clips.iter();
    clips.map(|clip| clip.id.clone()).collect()
}

fn jobs(scene: &Scene) -> Vec<Job> {
    scene.engine.jobs().borrow().clone()
}

fn export(job: &Job) -> &Export {
    match &job.state {
        JobState::Finished { export } => export,
        state => panic!("{state:?}"),
    }
}

#[tokio::test]
async fn three_clips_with_the_same_title_give_three_exports() {
    let scene = three_clips().await;
    // A clip that was never launched has no state.
    assert_eq!(jobs(&scene), []);

    scene
        .engine
        .generate_clips(&scene.project.id, &ids(&scene))
        .await
        .unwrap();

    let names = ["001_le-but.mp4", "002_le-but.mp4", "003_le-but.mp4"];
    assert_eq!(files(&scene.exports), names);
    let jobs = jobs(&scene);
    assert_eq!(jobs.len(), 3);
    for ((job, clip), name) in jobs.iter().zip(&scene.project.clips).zip(names) {
        assert_eq!(job.clip, *clip);
        assert_eq!(export(job).path, scene.exports.join(name));
        assert_eq!(export(job).renamed_from, None);
    }
}

/// Calls `act` with the jobs at each change, until none is waiting or running.
async fn follow(engine: &Engine, mut act: impl FnMut(&[Job])) {
    let mut jobs = engine.jobs();
    loop {
        jobs.changed().await.unwrap();
        let current = jobs.borrow_and_update().clone();
        act(&current);
        let active = |job: &Job| matches!(job.state, JobState::Waiting | JobState::Running { .. });
        if !current.iter().any(active) {
            return;
        }
    }
}

/// Launches all the clips of the scene, and calls `act` at each change.
async fn launch(scene: &Scene, act: impl FnMut(&[Job])) {
    let ids = ids(scene);
    let batch = scene.engine.generate_clips(&scene.project.id, &ids);
    let (launched, ()) = tokio::join!(batch, follow(&scene.engine, act));
    launched.unwrap();
}

fn status(job: &Job) -> &'static str {
    match job.state {
        JobState::Waiting => "waiting",
        JobState::Running { .. } => "running",
        JobState::Finished { .. } => "finished",
        JobState::Failed { .. } => "failed",
    }
}

#[tokio::test]
async fn the_clips_are_generated_one_by_one_in_the_order_of_the_list() {
    let scene = three_clips().await;
    let mut seen: Vec<Vec<&str>> = Vec::new();

    launch(&scene, |jobs| {
        seen.push(jobs.iter().map(status).collect());
        seen.dedup();
    })
    .await;

    // A state that is replaced at once is not always seen, but none can be out of order.
    let expected = [
        ["waiting", "waiting", "waiting"],
        ["running", "waiting", "waiting"],
        ["finished", "waiting", "waiting"],
        ["finished", "running", "waiting"],
        ["finished", "finished", "waiting"],
        ["finished", "finished", "running"],
        ["finished", "finished", "finished"],
    ];
    let mut expected = expected.iter();
    for states in &seen {
        assert!(expected.any(|state| state == &states[..]), "{seen:?}");
    }
    for turn in 0..3 {
        assert!(
            seen.iter().any(|states| states[turn] == "running"),
            "{seen:?}"
        );
    }
}

#[tokio::test]
async fn the_progress_goes_through_each_step_to_the_end() {
    let long = |output: PathBuf| {
        generate(
            "-f lavfi -i testsrc2=s=640x360:r=25:d=20 -c:v libx264 -pix_fmt yuv420p",
            output,
        )
    };
    let scene = Scene::new(long, 0.0, 20.0).await;
    let mut ratios = Vec::new();
    let mut verified = false;

    launch(&scene, |jobs| {
        if let JobState::Running { progress } = &jobs[0].state {
            // The final name only appears once the file is verified.
            assert!(!files(&scene.exports).contains(&"001_le-but.mp4".to_owned()));
            match progress {
                Progress::Preparation => assert!(ratios.is_empty()),
                Progress::Transcription => panic!("no subtitles were requested"),
                Progress::Rendering { ratio } => ratios.push(*ratio),
                Progress::Verification => verified = true,
            }
        }
    })
    .await;

    assert!(verified);
    assert!(ratios.is_sorted(), "{ratios:?}");
    assert!(
        ratios.iter().any(|ratio| *ratio > 0.0 && *ratio < 1.0),
        "{ratios:?}"
    );
}

#[tokio::test]
async fn a_failed_clip_does_not_stop_the_others() {
    let scene = three_clips().await;

    // Someone cleans the destination while the second clip is written.
    launch(&scene, |jobs| {
        if status(&jobs[1]) == "running" {
            for name in files(&scene.exports) {
                if name.starts_with(".clippy-") {
                    let _ = std::fs::remove_dir_all(scene.exports.join(name));
                }
            }
        }
    })
    .await;

    let jobs = jobs(&scene);
    assert_eq!(
        jobs.iter().map(status).collect::<Vec<_>>(),
        ["finished", "failed", "finished"]
    );
    assert_eq!(files(&scene.exports), ["001_le-but.mp4", "003_le-but.mp4"]);
    let JobState::Failed { log, .. } = &jobs[1].state else {
        unreachable!()
    };
    // Enough to understand the failure without the application.
    let source = scene.project.source.path.to_str().unwrap();
    for detail in ["Clip 2 : Le but", "De 0.5 s à 1 s", source, "ffmpeg"] {
        assert!(log.contains(detail), "{detail} : {log}");
    }

    // The failed clip can be launched again on its own.
    let failed = [scene.project.clips[1].id.clone()];
    let relaunched = scene.engine.generate_clips(&scene.project.id, &failed);
    relaunched.await.unwrap();
    assert_eq!(files(&scene.exports).len(), 3);
}

#[tokio::test]
async fn a_clip_changed_during_the_batch_is_generated_as_it_was_launched() {
    let scene = three_clips().await;
    let id = &scene.project.id;
    let second = &scene.project.clips[1];
    let mut changed = false;

    launch(&scene, |jobs| {
        if !changed && status(&jobs[0]) == "running" {
            changed = true;
            let draft = draft("Autre titre", 0.0, 2.0);
            scene.engine.update_clip(id, &second.id, draft).unwrap();
            let third = &scene.project.clips[2].id;
            scene.engine.delete_clip(id, third).unwrap();
            scene.engine.set_framing(id, 0.0).unwrap();
        }
    })
    .await;

    assert!(changed);
    let jobs = jobs(&scene);
    assert_eq!(
        files(&scene.exports),
        ["001_le-but.mp4", "002_le-but.mp4", "003_le-but.mp4"]
    );
    // The job keeps the definition it used, so that the difference can be shown.
    assert_eq!(jobs[1].clip, *second);
    assert_eq!(jobs[1].settings.framing, 0.5);
    let project = scene.engine.last_project().unwrap().unwrap();
    assert_eq!(project.clips[1].title, "Autre titre");
    assert_eq!(project.render_settings.framing, 0.0);
}

/// Launches all the clips, and checks that none was.
async fn refusal(engine: &Engine, scene: &Scene) -> GenerationError {
    let before = files(&scene.exports);
    let refused = engine
        .generate_clips(&scene.project.id, &ids(scene))
        .await
        .unwrap_err();
    assert_eq!(*engine.jobs().borrow(), []);
    assert_eq!(files(&scene.exports), before);
    refused
}

#[tokio::test]
async fn an_invalid_definition_prevents_the_whole_batch() {
    let scene = three_clips().await;
    let shorter = generate(
        "-f lavfi -i testsrc2=s=320x240:r=25:d=0.8 -c:v libx264 -pix_fmt yuv420p",
        scene.exports.with_file_name("shorter.mp4"),
    );
    let id = &scene.project.id;
    scene.engine.replace_source(id, &shorter).await.unwrap();

    let too_long = |position, end| RefusedClip {
        position,
        title: "Le but".to_owned(),
        errors: vec![ClipFieldError {
            field: ClipField::End,
            value: end,
            rule: ClipRule::WithinSource { duration: 0.8 },
        }],
    };
    assert_eq!(
        refusal(&scene.engine, &scene).await,
        GenerationError::InvalidClips {
            clips: vec![too_long(2, 1.0), too_long(3, 1.5)]
        }
    );

    // The clip that is still valid can be launched without the others.
    let valid = [scene.project.clips[0].id.clone()];
    let launched = scene.engine.generate_clips(&scene.project.id, &valid);
    launched.await.unwrap();
    assert_eq!(files(&scene.exports), ["001_le-but.mp4"]);
}

#[tokio::test]
async fn a_missing_dependency_prevents_the_whole_batch() {
    let scene = three_clips().await;
    let app_data = scene.exports.with_file_name("data");
    let tools = scene.exports.with_file_name("tools");
    std::fs::create_dir(&tools).unwrap();
    let engine = Engine::open(
        &app_data,
        SearchPaths {
            path_dirs: vec![tools.clone()],
            ..SearchPaths::default()
        },
    );
    assert_eq!(
        refusal(&engine, &scene).await,
        GenerationError::FfmpegUnavailable
    );

    // An FFmpeg that runs, but was built without the encoder of the exports.
    std::os::unix::fs::symlink(find_tool("ffprobe"), tools.join("ffprobe")).unwrap();
    let script = format!(
        "#!/bin/sh\n\"{}\" \"$@\" | grep -v libx264\n",
        find_tool("ffmpeg").display()
    );
    let ffmpeg = tools.join("ffmpeg");
    std::fs::write(&ffmpeg, script).unwrap();
    let executable = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&ffmpeg, executable).unwrap();
    assert_eq!(
        refusal(&engine, &scene).await,
        GenerationError::FfmpegUnavailable
    );
}

#[tokio::test]
async fn an_unusable_destination_prevents_the_whole_batch() {
    let scene = three_clips().await;
    let missing = scene.exports.join("absent");
    let id = &scene.project.id;
    scene.engine.set_destination(id, &missing).unwrap();

    assert_eq!(
        refusal(&scene.engine, &scene).await,
        GenerationError::DestinationNotFound { path: missing }
    );
}

#[tokio::test]
async fn an_empty_selection_or_a_clip_already_in_the_queue_is_refused() {
    let scene = three_clips().await;
    let (engine, id) = (&scene.engine, &scene.project.id);
    assert_eq!(
        engine.generate_clips(id, &[]).await,
        Err(GenerationError::NothingToGenerate)
    );

    let all = ids(&scene);
    let (first, second) = tokio::join!(
        engine.generate_clips(id, &all[..2]),
        engine.generate_clips(id, &all[1..])
    );

    // Whichever comes first, the other one launches nothing.
    let results = [first, second];
    assert!(results.contains(&Ok(())), "{results:?}");
    assert!(
        results.contains(&Err(GenerationError::AlreadyLaunched)),
        "{results:?}"
    );
    assert_eq!(files(&scene.exports).len(), 2);
}

#[tokio::test]
async fn a_batch_launched_during_another_one_waits_for_its_turn() {
    let scene = three_clips().await;
    let (engine, id) = (&scene.engine, &scene.project.id);
    let all = ids(&scene);
    let mut at_most_one_running = true;

    let (first, second, ()) = tokio::join!(
        engine.generate_clips(id, &all[..2]),
        engine.generate_clips(id, &all[2..]),
        follow(engine, |jobs| {
            let running = jobs.iter().filter(|job| status(job) == "running");
            at_most_one_running &= running.count() <= 1;
        })
    );

    assert_eq!((first, second), (Ok(()), Ok(())));
    assert!(at_most_one_running);
    assert_eq!(files(&scene.exports).len(), 3);
}

#[tokio::test]
async fn the_whole_state_can_be_asked_again_at_any_time() {
    let scene = three_clips().await;
    let mut asked = 0;

    // Like an interface that is reloaded: it only knows what it asks now.
    launch(&scene, |jobs| {
        let again = scene.engine.jobs().borrow().clone();
        assert_eq!(again, jobs);
        asked += 1;
    })
    .await;

    assert!(asked > 3, "{asked}");
    assert_eq!(jobs(&scene).len(), 3);
}
