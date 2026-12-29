//! Tests du changement de projet et de la source déplacée ou remplacée, tous écrits à
//! travers la façade du moteur, avec le vrai FFmpeg.

mod common;

use std::path::PathBuf;

use clippy_lib::engine::{
    ClipDraft, ClipField, ClipFieldError, ClipRule, Engine, GenerationError, InvalidClip, Project,
    ProjectCheck, ProjectError, RefusedClip,
};
use common::{
    add_manual_clip, create_project, generate, generate_clip, generate_video, open_engine,
};
use tempfile::TempDir;

fn draft(title: &str, start: f64, end: f64) -> ClipDraft {
    ClipDraft {
        title: title.to_owned(),
        start,
        end,
    }
}

#[tokio::test]
async fn a_previous_project_is_reopened_from_the_list() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    assert_eq!(engine.projects().unwrap().projects, []);
    let first = engine
        .create_project(&generate_video(dir.path().join("Première.mp4")))
        .await
        .unwrap();
    let second = engine
        .create_project(&generate_video(dir.path().join("Seconde.mp4")))
        .await
        .unwrap();
    let first = add_manual_clip(&engine, &first.id, draft("Le but", 0.0, 1.0));

    // The last one modified comes first.
    let list = engine.projects().unwrap();
    let listed: Vec<(&str, PathBuf, usize)> = list
        .projects
        .iter()
        .map(|project| (&*project.id, project.source.clone(), project.clip_count))
        .collect();
    assert_eq!(
        listed,
        [
            (&*first.id, dir.path().join("Première.mp4"), 1),
            (&*second.id, dir.path().join("Seconde.mp4"), 0),
        ]
    );
    assert_eq!(list.unreadable, []);
    assert_eq!(engine.last_project(), Ok(Some(second)));

    assert_eq!(engine.open_project(&first.id), Ok(first.clone()));

    // It is now the open one, including after a restart.
    assert_eq!(open_engine(&app_data).last_project(), Ok(Some(first)));
}

#[tokio::test]
async fn an_unreadable_project_does_not_hide_the_others_nor_replace_the_open_one() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let video = generate_video(dir.path().join("video.mp4"));
    let damaged = engine.create_project(&video).await.unwrap();
    let open: Project = engine.create_project(&video).await.unwrap();
    let path = app_data
        .join("projects")
        .join(format!("{}.json", damaged.id));
    std::fs::write(&path, "{").unwrap();
    let error = ProjectError::UnreadableProject { path };

    let list = engine.projects().unwrap();
    assert_eq!(list.projects.len(), 1);
    assert_eq!(list.projects[0].id, open.id);
    assert_eq!(list.unreadable, std::slice::from_ref(&error));

    assert_eq!(engine.open_project(&damaged.id), Err(error));
    assert_eq!(
        engine.open_project("unknown"),
        Err(ProjectError::ProjectNotFound)
    );
    assert_eq!(engine.last_project(), Ok(Some(open)));
}

#[tokio::test]
async fn a_moved_source_is_reported_and_can_be_designated_again() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let id = create_project(&engine, dir.path()).await;
    engine.set_destination(&id, dir.path()).unwrap();
    let project = add_manual_clip(&engine, &id, draft("Le but", 0.5, 1.0));
    let check = |source_found| {
        Ok(ProjectCheck {
            source_found,
            invalid_clips: vec![],
        })
    };
    assert_eq!(engine.check_project(&id), check(true));

    let moved = dir.path().join("Vidéos de l'été.mp4");
    std::fs::rename(&project.source.path, &moved).unwrap();

    // The project opens all the same, with its clips.
    assert_eq!(engine.open_project(&id), Ok(project.clone()));
    assert_eq!(
        open_engine(&app_data).last_project(),
        Ok(Some(project.clone()))
    );
    assert_eq!(engine.check_project(&id), check(false));
    assert_eq!(
        generate_clip(&engine, &project, 0).await,
        Err(GenerationError::SourceNotFound {
            path: project.source.path.clone()
        })
    );

    let repaired = engine.replace_source(&id, &moved).await.unwrap();

    let mut expected = project.clone();
    expected.source.path = moved;
    assert_eq!(repaired, expected);
    assert_eq!(engine.check_project(&id), check(true));
    assert_eq!(open_engine(&app_data).last_project(), Ok(Some(repaired)));
    let export = generate_clip(&engine, &project, 0).await;
    assert!(export.is_ok(), "{export:?}");
}

#[tokio::test]
async fn a_file_that_is_not_a_video_does_not_replace_the_source() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    let project = add_manual_clip(&engine, &id, draft("Le but", 0.5, 1.0));
    let text = dir.path().join("notes.mp4");
    std::fs::write(&text, "Ceci n'est pas une vidéo.").unwrap();

    for (file, error) in [
        (text, ProjectError::UnreadableVideo),
        (dir.path().join("absent.mp4"), ProjectError::FileNotFound),
    ] {
        assert_eq!(engine.replace_source(&id, &file).await, Err(error));
    }
    assert_eq!(engine.last_project(), Ok(Some(project)));
}

#[tokio::test]
async fn the_clips_that_exceed_a_shorter_source_are_reported_and_never_deleted() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let id = create_project(&engine, dir.path()).await;
    engine.set_destination(&id, dir.path()).unwrap();
    for (start, end) in [(0.0, 0.5), (0.5, 1.5), (1.5, 2.0)] {
        add_manual_clip(&engine, &id, draft("Le but", start, end));
    }
    let project = engine.last_project().unwrap().unwrap();
    let shorter = generate(
        "-f lavfi -i testsrc2=s=240x320:r=30:d=1 -c:v libx264 -pix_fmt yuv420p",
        dir.path().join("shorter.mp4"),
    );

    let replaced = engine.replace_source(&id, &shorter).await.unwrap();

    // The characteristics are those of the new file.
    let source = &replaced.source;
    assert_eq!((source.duration, source.frame_rate), (1.0, 30.0));
    assert_eq!((source.width, source.height), (240, 320));
    assert!(!source.has_audio);
    assert_eq!(replaced.clips, project.clips);
    assert_eq!(
        open_engine(&app_data).last_project(),
        Ok(Some(replaced.clone()))
    );

    let too_long = |end| {
        vec![ClipFieldError {
            field: ClipField::End,
            value: end,
            rule: ClipRule::WithinSource { duration: 1.0 },
        }]
    };
    let [_, second, third] = &replaced.clips[..] else {
        panic!("{:?}", replaced.clips)
    };
    let invalid = |clip_id: &str, end| InvalidClip {
        clip_id: clip_id.to_owned(),
        errors: too_long(end),
    };
    assert_eq!(
        engine.check_project(&id),
        Ok(ProjectCheck {
            source_found: true,
            invalid_clips: vec![invalid(&second.id, 1.5), invalid(&third.id, 2.0)],
        })
    );

    // The same rule applies before a generation: only the suitable clip can be generated.
    assert_eq!(
        generate_clip(&engine, &replaced, 1).await,
        Err(GenerationError::InvalidClips {
            clips: vec![RefusedClip {
                position: 2,
                title: "Le but".to_owned(),
                errors: too_long(1.5)
            }]
        })
    );
    let export = generate_clip(&engine, &replaced, 0).await;
    assert!(export.is_ok(), "{export:?}");

    // Once shortened, the clip is no longer reported.
    engine
        .update_clip(&id, &second.id, draft("Le but", 0.5, 1.0))
        .unwrap();
    let check = engine.check_project(&id).unwrap();
    assert_eq!(check.invalid_clips, [invalid(&third.id, 2.0)]);
}

#[tokio::test]
async fn a_project_is_renamed_and_named_after_its_video_again() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let id = create_project(&engine, dir.path()).await;
    let title = |engine: &Engine| engine.projects().unwrap().projects[0].title.clone();
    assert_eq!(title(&engine), None);

    let renamed = engine.rename_project(&id, "  La Sirène ").unwrap();

    assert_eq!(renamed.title.as_deref(), Some("La Sirène"));
    assert_eq!(title(&open_engine(&app_data)), renamed.title);

    assert_eq!(engine.rename_project(&id, " ").unwrap().title, None);
    assert_eq!(
        engine.rename_project("unknown", "Titre"),
        Err(ProjectError::ProjectNotFound)
    );
}

#[tokio::test]
async fn a_deleted_project_leaves_the_video_and_the_exports() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let other = create_project(&engine, dir.path()).await;
    let id = create_project(&engine, dir.path()).await;
    engine.set_destination(&id, dir.path()).unwrap();
    let project = add_manual_clip(&engine, &id, draft("Le but", 0.5, 1.0));
    let export = generate_clip(&engine, &project, 0).await.unwrap();

    assert_eq!(engine.delete_project(&id), Ok(()));

    let list = engine.projects().unwrap().projects;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, other);
    assert!(!list[0].downloaded);
    assert_eq!(engine.open_project(&id), Err(ProjectError::ProjectNotFound));
    assert_eq!(
        engine.delete_project(&id),
        Err(ProjectError::ProjectNotFound)
    );
    // It was the last one: there is nothing to restore.
    assert_eq!(open_engine(&app_data).last_project(), Ok(None));
    assert!(engine.jobs().borrow().is_empty());
    assert!(project.source.path.exists());
    assert!(export.path.exists());
}
