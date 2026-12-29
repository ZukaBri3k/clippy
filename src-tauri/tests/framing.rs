//! Tests du cadrage de chaque clip, écrits à travers la façade du moteur. Les tests de
//! génération vérifient la zone visible dans les exports.

mod common;

use std::path::Path;

use clippy_lib::engine::{Framing, FramingMode, GamingSettings, ImportMode, Project, ProjectError};
use common::{
    Scene, draft, export, generate, generate_video, ids, jobs, manual, open_engine, set_position,
    three_clips,
};
use serde_json::{Value, json};

fn positions(project: &Project) -> Vec<f64> {
    let clips = project.clips.iter();
    clips.map(|clip| clip.framing.position).collect()
}

fn data_dir(scene: &Scene) -> std::path::PathBuf {
    scene.exports.with_file_name("data")
}

#[tokio::test]
async fn a_new_clip_is_automatic_when_the_zone_can_move_and_leaves_the_others_alone() {
    // The exchange format does not hold the framing: it is ignored like any unknown field.
    let json = r#"{ "clips": [{ "start": 0, "end": 1, "framing": { "position": 0.9 } }] }"#;
    for (size, mode) in [
        ("640x360", FramingMode::Automatic),
        ("360x640", FramingMode::Manual),
    ] {
        let video = |output| {
            let video = format!("-f lavfi -i testsrc2=s={size}:r=25:d=2 -pix_fmt yuv420p");
            generate(&video, output)
        };
        // Its clip is manual.
        let scene = Scene::new(video, 0.0, 1.0).await;
        set_position(&scene, 0, 0.1);
        let id = &scene.project.id;
        let new = Framing {
            mode,
            position: 0.5,
            split_screen: false,
            corrections: vec![],
            gaming: GamingSettings::default(),
        };

        scene.engine.add_clip(id, draft("", 0.0, 1.0)).unwrap();
        let import = |mode| scene.engine.import_clips(id, json, mode).unwrap();
        let framings = |project: Project| -> Vec<Framing> {
            project
                .clips
                .iter()
                .map(|clip| clip.framing.clone())
                .collect()
        };
        assert_eq!(
            framings(import(ImportMode::Append)),
            [manual(0.1), new.clone(), new.clone()]
        );
        assert_eq!(framings(import(ImportMode::Replace)), [new]);
    }
}

#[tokio::test]
async fn the_framing_of_a_clip_is_saved_and_leaves_the_others_alone() {
    let scene = three_clips().await;

    let project = set_position(&scene, 1, 0.2);

    assert_eq!(positions(&project), [0.5, 0.2, 0.5]);
    let reopened = open_engine(&data_dir(&scene)).last_project();
    assert_eq!(reopened, Ok(Some(project)));
}

#[tokio::test]
async fn a_framing_is_applied_to_several_clips_at_once_or_to_none() {
    let scene = three_clips().await;
    let id = &scene.project.id;
    let all = ids(&scene);

    let project = scene.engine.set_framing(id, &all, manual(0.8)).unwrap();
    assert_eq!(positions(&project), [0.8, 0.8, 0.8]);

    let with_unknown = [all[0].clone(), "unknown".to_owned()];
    assert_eq!(
        scene.engine.set_framing(id, &with_unknown, manual(0.1)),
        Err(ProjectError::ClipNotFound)
    );
    assert_eq!(scene.engine.last_project(), Ok(Some(project)));
}

#[tokio::test]
async fn changing_the_title_or_the_limits_of_a_clip_keeps_its_framing() {
    let scene = three_clips().await;
    set_position(&scene, 1, 0.3);

    let project = scene
        .engine
        .update_clip(&scene.project.id, &ids(&scene)[1], draft("Autre", 0.1, 1.9))
        .unwrap();

    assert_eq!(project.clips[1].title, "Autre");
    assert_eq!(positions(&project), [0.5, 0.3, 0.5]);
}

#[tokio::test]
async fn the_choice_of_a_split_screen_survives_a_manual_framing() {
    let scene = three_clips().await;
    let id = &scene.project.id;
    let all = ids(&scene);
    let set = |clips: &[String], mode, split_screen| {
        let engine = &scene.engine;
        engine
            .set_framing_mode(id, clips, mode, split_screen)
            .unwrap()
    };
    let choices = |project: &Project| -> Vec<bool> {
        let clips = project.clips.iter();
        clips.map(|clip| clip.framing.split_screen).collect()
    };
    set(&all[..1], FramingMode::Automatic, true);

    set(&all, FramingMode::Manual, false);
    let project = scene.engine.set_framing(id, &all, manual(0.3)).unwrap();

    assert_eq!(choices(&project), [true, false, false]);
    let reopened = open_engine(&data_dir(&scene)).last_project();
    assert_eq!(reopened, Ok(Some(project)));
    let project = set(&all, FramingMode::Automatic, false);
    assert_eq!(choices(&project), [false; 3]);
}

/// During its trial, the split screen was a mode of its own.
#[tokio::test]
async fn a_project_from_the_trial_of_the_split_screen_is_still_read() {
    let scene = three_clips().await;
    scene.generate(0).await.unwrap();
    let path = data_dir(&scene).join(format!("projects/{}.json", scene.project.id));
    let mut file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let before = json!({ "mode": "split", "position": 0.7 });
    file["project"]["clips"][0]["framing"] = before.clone();
    file["jobs"][0]["clip"]["framing"] = before;
    std::fs::write(&path, file.to_string()).unwrap();

    let engine = open_engine(&data_dir(&scene));
    let project = engine.last_project().unwrap().unwrap();

    let expected = Framing {
        mode: FramingMode::Automatic,
        position: 0.7,
        split_screen: true,
        corrections: vec![],
        gaming: GamingSettings::default(),
    };
    assert_eq!(project.clips[0].framing, expected);
    assert_eq!(project.clips[1].framing, manual(0.5));
    assert_eq!(engine.jobs().borrow()[0].clip.framing, expected);
}

/// Rewrites the project file as the versions with one framing for the whole project did.
/// `None` stands for the even older ones, without any framing.
fn write_as_before(data_dir: &Path, id: &str, framing: Option<f64>, job_framing: Option<f64>) {
    let path = data_dir.join(format!("projects/{id}.json"));
    let mut file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let set = |settings: &mut Value, framing: Option<f64>| {
        settings.as_object_mut().unwrap().remove("framing");
        if let Some(framing) = framing {
            settings["framing"] = json!(framing);
        }
    };
    let forget = |clip: &mut Value| {
        let removed = clip.as_object_mut().unwrap().remove("framing");
        assert!(removed.is_some());
    };
    set(&mut file["project"]["renderSettings"], framing);
    for clip in file["project"]["clips"].as_array_mut().unwrap() {
        forget(clip);
    }
    for job in file["jobs"].as_array_mut().unwrap() {
        set(&mut job["settings"], job_framing);
        forget(&mut job["clip"]);
    }
    std::fs::write(&path, file.to_string()).unwrap();
}

#[tokio::test]
async fn an_old_project_gives_its_framing_to_each_clip_and_to_each_job() {
    let scene = three_clips().await;
    scene.generate(0).await.unwrap();
    let id = &scene.project.id;

    for (saved, job_saved, expected, job_expected) in [
        // The export still matches its clip.
        (Some(0.2), Some(0.2), 0.2, 0.2),
        // The framing was moved after the export, which was already out of date.
        (Some(0.7), Some(0.2), 0.7, 0.2),
        (None, None, 0.5, 0.5),
    ] {
        write_as_before(&data_dir(&scene), id, saved, job_saved);

        let engine = open_engine(&data_dir(&scene));
        let project = engine.last_project().unwrap().unwrap();

        assert_eq!(project.clips.len(), 3);
        assert!(
            project
                .clips
                .iter()
                .all(|clip| clip.framing == manual(expected))
        );
        let jobs = engine.jobs().borrow().clone();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].clip.framing, manual(job_expected));
        assert_eq!(jobs[0].clip == project.clips[0], expected == job_expected);

        // The conversion is kept with the next change, whatever it is.
        let first = std::slice::from_ref(&project.clips[0].id);
        engine.set_framing(id, first, manual(0.9)).unwrap();
        let reopened = open_engine(&data_dir(&scene));
        let project = reopened.last_project().unwrap().unwrap();
        assert_eq!(positions(&project), [0.9, expected, expected]);
        let jobs = reopened.jobs().borrow().clone();
        assert_eq!(jobs[0].clip.framing, manual(job_expected));
    }
}

#[tokio::test]
async fn an_export_keeps_the_framing_of_its_launch() {
    let scene = Scene::new(generate_video, 0.0, 0.5).await;
    set_position(&scene, 0, 0.2);
    scene.generate(0).await.unwrap();

    let project = set_position(&scene, 0, 0.6);

    // The difference tells that the export is out of date, even after a restart.
    assert_eq!(project.clips[0].framing, manual(0.6));
    let engine = open_engine(&data_dir(&scene));
    engine.last_project().unwrap();
    for jobs in [jobs(&scene), engine.jobs().borrow().clone()] {
        export(&jobs[0]);
        assert_eq!(jobs[0].clip.framing, manual(0.2));
    }
}
