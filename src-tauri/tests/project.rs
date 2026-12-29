//! Tests de la création et de la restauration d'un projet, tous écrits à travers la
//! façade du moteur, avec le vrai FFmpeg et des vidéos générées pendant les tests.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use clippy_lib::engine::{
    Clip, ClipDraft, ClipField, ClipFieldError, ClipRule, Engine, Project, ProjectError,
    RenderSettings, SearchPaths,
};
use common::{create_project, generate, generate_video, open_engine};
use tempfile::TempDir;

#[tokio::test]
async fn a_project_is_restored_when_the_application_is_reopened() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("not created yet");
    let video = generate_video(dir.path().join("L'été à la plage.mp4"));
    let engine = open_engine(&app_data);
    assert_eq!(engine.last_project().unwrap(), None);

    let created = engine.create_project(&video).await.unwrap();
    drop(engine);
    let restored = open_engine(&app_data).last_project().unwrap();

    assert_eq!(created.source.path, video);
    assert_eq!((created.source.width, created.source.height), (320, 240));
    assert!((created.source.duration - 2.0).abs() < 0.05);
    assert_eq!(created.source.frame_rate, 25.0);
    assert!(created.source.has_audio);
    assert!(!created.source.hdr);
    assert_eq!(restored, Some(created));
}

#[tokio::test]
async fn the_characteristics_are_those_of_the_displayed_image() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    // Pixels 4/3 times wider than high: 1440 × 1080 is displayed as 1920 × 1080.
    let anamorphic = generate(
        "-f lavfi -i testsrc2=s=1440x1080:r=30000/1001:d=0.2 -vf setsar=4/3 \
         -c:v libx264 -pix_fmt yuv420p",
        dir.path().join("anamorphic.mp4"),
    );
    let rotated = generate(
        &format!("-display_rotation 90 -i {} -c copy", anamorphic.display()),
        dir.path().join("rotated.mp4"),
    );
    let upside_down = generate(
        &format!("-display_rotation 180 -i {} -c copy", anamorphic.display()),
        dir.path().join("upside-down.mp4"),
    );

    for (video, size) in [
        (anamorphic, (1920, 1080)),
        (rotated, (1080, 1920)),
        (upside_down, (1920, 1080)),
    ] {
        let source = engine.create_project(&video).await.unwrap().source;
        assert_eq!((source.width, source.height), size, "{video:?}");
        assert!((source.frame_rate - 29.97).abs() < 0.001);
    }
}

#[tokio::test]
async fn a_source_without_audio_or_in_hdr_is_accepted_and_reported() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let silent_hdr = |name: &str, transfer: &str| {
        generate(
            &format!(
                "-f lavfi -i testsrc2=s=320x240:r=25:d=0.2 \
                 -vf format=yuv420p10le,setparams=color_primaries=bt2020:color_trc={transfer}:colorspace=bt2020nc \
                 -c:v libx264"
            ),
            dir.path().join(name),
        )
    };

    for (video, hdr) in [
        (silent_hdr("pq.mp4", "smpte2084"), true),
        (silent_hdr("hlg.mp4", "arib-std-b67"), true),
        // Ten bits and wide colours are not enough to make an HDR image.
        (silent_hdr("sdr.mp4", "bt2020-10"), false),
    ] {
        let source = engine.create_project(&video).await.unwrap().source;
        assert!(!source.has_audio);
        assert_eq!(source.hdr, hdr, "{video:?}");
    }
}

#[tokio::test]
async fn a_file_that_is_not_a_video_is_refused_without_creating_a_project() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let text = dir.path().join("notes.mp4");
    std::fs::write(&text, "Ceci n'est pas une vidéo.").unwrap();
    let truncated = generate_video(dir.path().join("truncated.mp4"));
    let half = std::fs::read(&truncated).unwrap();
    std::fs::write(&truncated, &half[..half.len() / 2]).unwrap();
    let sound = generate(
        "-f lavfi -i sine=d=1 -c:a aac",
        dir.path().join("sound.mp4"),
    );
    let sound_with_cover = generate(
        "-f lavfi -i sine=d=1 -f lavfi -i color=s=64x64 -map 0 -map 1 -frames:v 1 \
         -c:v png -disposition:v attached_pic",
        dir.path().join("cover.mp3"),
    );
    let image = generate(
        "-f lavfi -i testsrc2=s=64x64 -frames:v 1",
        dir.path().join("image.png"),
    );

    for (file, error) in [
        (dir.path().join("absent.mp4"), ProjectError::FileNotFound),
        (dir.path().to_owned(), ProjectError::UnreadableVideo),
        (text, ProjectError::UnreadableVideo),
        (truncated, ProjectError::UnreadableVideo),
        (image, ProjectError::UnreadableVideo),
        (sound, ProjectError::NoVideoTrack),
        (sound_with_cover, ProjectError::NoVideoTrack),
    ] {
        assert_eq!(engine.create_project(&file).await, Err(error), "{file:?}");
    }
    assert_eq!(engine.last_project(), Ok(None));
    assert!(!app_data.exists());
}

#[tokio::test]
async fn without_ffprobe_the_refusal_does_not_blame_the_video() {
    let dir = TempDir::new().unwrap();
    let video = generate_video(dir.path().join("video.mp4"));
    let engine = Engine::open(dir.path().join("data"), SearchPaths::default());

    assert_eq!(
        engine.create_project(&video).await,
        Err(ProjectError::FfprobeNotFound)
    );
}

/// Adds a `clap` box to a video without sound: players then only show the centre of the
/// image. FFmpeg reads this box but cannot write it.
fn crop_in_container(video: &Path, width: u32, height: u32) {
    let mut bytes = std::fs::read(video).unwrap();
    let find = |bytes: &[u8], name: &str| {
        let name = name.as_bytes();
        bytes.windows(4).position(|window| window == name).unwrap() - 4
    };
    let clap: Vec<u8> = [40, u32::from_be_bytes(*b"clap")]
        .into_iter()
        .chain([width, 1, height, 1, 0, 1, 0, 1])
        .flat_map(u32::to_be_bytes)
        .collect();
    for parent in ["moov", "trak", "mdia", "minf", "stbl", "stsd", "avc1"] {
        let start = find(&bytes, parent);
        let size = u32::from_be_bytes(bytes[start..start + 4].try_into().unwrap());
        bytes[start..start + 4].copy_from_slice(&(size + 40).to_be_bytes());
    }
    let position = find(&bytes, "pasp");
    bytes.splice(position..position, clap);
    std::fs::write(video, bytes).unwrap();
}

#[tokio::test]
async fn the_part_hidden_by_the_container_is_not_counted() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let video = generate(
        "-f lavfi -i testsrc2=s=1920x1088:r=25:d=0.2 -c:v libx264 -pix_fmt yuv420p",
        dir.path().join("cropped.mp4"),
    );
    crop_in_container(&video, 1920, 1080);

    let source = engine.create_project(&video).await.unwrap().source;

    assert_eq!((source.width, source.height), (1920, 1080));
}

#[tokio::test]
async fn a_damaged_video_is_refused_even_when_its_header_is_intact() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    // Videos made for the web start with their header: a partial download still has it.
    let complete = generate(
        "-f lavfi -i testsrc2=s=320x240:r=25:d=4 -f lavfi -i sine=d=4 \
         -c:v libx264 -pix_fmt yuv420p -c:a aac -movflags +faststart",
        dir.path().join("complete.mp4"),
    );
    let content = std::fs::read(&complete).unwrap();
    let write = |name: &str, content: &[u8]| {
        let path = dir.path().join(name);
        std::fs::write(&path, content).unwrap();
        path
    };
    let half = write("half.mp4", &content[..content.len() / 2]);
    let almost = write("almost.mp4", &content[..content.len() * 9 / 10]);
    let data = content.windows(4).position(|name| name == b"mdat").unwrap() + 4;
    let mut erased = content.clone();
    erased[data..].fill(0);
    let erased = write("erased.mp4", &erased);

    assert!(engine.create_project(&complete).await.is_ok());
    for (video, error) in [
        (half, ProjectError::IncompleteVideo),
        (almost, ProjectError::IncompleteVideo),
        (erased, ProjectError::UnreadableVideo),
    ] {
        assert_eq!(engine.create_project(&video).await, Err(error), "{video:?}");
    }
}

#[tokio::test]
async fn the_duration_is_the_one_of_the_image() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let video = generate(
        "-f lavfi -i testsrc2=s=320x240:r=25:d=1 -f lavfi -i sine=d=3 \
         -c:v libx264 -pix_fmt yuv420p -c:a aac",
        dir.path().join("longer sound.mp4"),
    );

    let source = engine.create_project(&video).await.unwrap().source;

    assert!((source.duration - 1.0).abs() < 0.05, "{}", source.duration);
}

/// The only project file of the application data.
fn project_file(app_data: &Path) -> PathBuf {
    let files: Vec<PathBuf> = std::fs::read_dir(app_data.join("projects"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    files.into_iter().next().unwrap()
}

/// The files are copied from what version 0.1.0 wrote: they must not follow the code when
/// the format changes, since installing a new version keeps the data of the previous one.
#[test]
fn a_project_created_by_version_0_1_0_is_still_restored() {
    let app_data = TempDir::new().unwrap();
    let id = "66257119-6786-4cfe-a73d-a018cc304221";
    std::fs::create_dir(app_data.path().join("projects")).unwrap();
    std::fs::write(
        app_data.path().join("last-project.json"),
        format!(r#"{{ "id": "{id}" }}"#),
    )
    .unwrap();
    std::fs::write(
        app_data.path().join(format!("projects/{id}.json")),
        r#"{
  "version": 1,
  "project": {
    "id": "66257119-6786-4cfe-a73d-a018cc304221",
    "source": {
      "path": "/Users/moi/Movies/L'été à la plage.mp4",
      "duration": 2349.2,
      "width": 1920,
      "height": 1080,
      "frameRate": 25.0,
      "hasAudio": true,
      "hdr": false
    }
  }
}"#,
    )
    .unwrap();

    let project = open_engine(app_data.path())
        .last_project()
        .unwrap()
        .unwrap();

    assert_eq!(project.id, id);
    let source = project.source;
    assert_eq!(
        source.path,
        Path::new("/Users/moi/Movies/L'été à la plage.mp4")
    );
    assert_eq!(source.duration, 2349.2);
    assert_eq!((source.width, source.height), (1920, 1080));
    assert_eq!(source.frame_rate, 25.0);
    assert!(source.has_audio);
    assert!(!source.hdr);
    assert_eq!(project.clips, []);
    assert_eq!(project.reference, None);
}

/// The first projects that could be generated only have a destination.
#[tokio::test]
async fn a_project_saved_with_only_a_destination_has_the_default_settings() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let video = generate_video(dir.path().join("video.mp4"));
    open_engine(&app_data).create_project(&video).await.unwrap();
    let file = project_file(&app_data);
    let mut content: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    content["project"]["renderSettings"] = serde_json::json!({ "destination": "/exports" });
    std::fs::write(&file, content.to_string()).unwrap();

    let project = open_engine(&app_data).last_project().unwrap().unwrap();

    let expected = RenderSettings {
        destination: Some("/exports".into()),
        ..RenderSettings::default()
    };
    assert_eq!(project.render_settings, expected);
}

#[tokio::test]
async fn a_project_that_cannot_be_restored_is_reported_and_left_untouched() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let video = generate_video(dir.path().join("video.mp4"));
    let engine = open_engine(&app_data);
    engine.create_project(&video).await.unwrap();
    let file = project_file(&app_data);
    let content = std::fs::read_to_string(&file).unwrap();
    let from_the_future = content.replacen("\"version\": 1", "\"version\": 2", 1);
    assert_ne!(from_the_future, content);

    for (content, error) in [
        (
            "{ \"version\": 1, ",
            ProjectError::UnreadableProject { path: file.clone() },
        ),
        // A later version may organise the rest of the file in any way.
        (
            "{ \"version\": 2 }",
            ProjectError::NewerProject { path: file.clone() },
        ),
        (
            &from_the_future,
            ProjectError::NewerProject { path: file.clone() },
        ),
    ] {
        std::fs::write(&file, content).unwrap();
        assert_eq!(open_engine(&app_data).last_project(), Err(error));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), content);
    }

    // The application remains usable.
    let engine = open_engine(&app_data);
    let created = engine.create_project(&video).await.unwrap();
    assert_eq!(engine.last_project(), Ok(Some(created)));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), from_the_future);
}

#[tokio::test]
async fn a_project_that_cannot_be_saved_leaves_the_previous_one_in_place() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let video = generate_video(dir.path().join("video.mp4"));
    let engine = open_engine(&app_data);
    let previous = engine.create_project(&video).await.unwrap();
    let set_writable = |path: &Path, writable: bool| {
        let mode = if writable { 0o755 } else { 0o555 };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };

    // First the project itself cannot be written, then the note of which one is open.
    for read_only in [app_data.join("projects"), app_data.clone()] {
        set_writable(&read_only, false);
        let refused = engine.create_project(&video).await;
        set_writable(&read_only, true);

        assert!(
            matches!(refused, Err(ProjectError::NotSaved { .. })),
            "{refused:?}"
        );
        assert_eq!(
            open_engine(&app_data).last_project(),
            Ok(Some(previous.clone()))
        );
        project_file(&app_data);
    }
}

#[tokio::test]
async fn the_source_is_neither_copied_nor_modified() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let video = generate_video(dir.path().join("video.mp4"));
    let content = std::fs::read(&video).unwrap();
    let modified = std::fs::metadata(&video).unwrap().modified().unwrap();

    let project = open_engine(&app_data).create_project(&video).await.unwrap();

    assert_eq!(project.source.path, video);
    assert_eq!(std::fs::read(&video).unwrap(), content);
    assert_eq!(
        std::fs::metadata(&video).unwrap().modified().unwrap(),
        modified
    );
    // The project is the only file created, and it is too small to hold the video.
    let saved = std::fs::metadata(project_file(&app_data)).unwrap().len();
    assert!(saved < content.len() as u64);
}

fn draft(title: &str, start: f64, end: f64) -> ClipDraft {
    ClipDraft {
        title: title.to_owned(),
        start,
        end,
    }
}

#[tokio::test]
async fn an_added_clip_is_restored_with_its_decimals() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let video = generate_video(dir.path().join("video.mp4"));
    let engine = open_engine(&app_data);
    let created = engine.create_project(&video).await.unwrap();
    assert_eq!(created.clips, []);

    let project = engine
        .add_clip(&created.id, draft("L'accroche", 0.123456, 1.7))
        .unwrap();

    let [clip] = &project.clips[..] else {
        panic!("{:?}", project.clips)
    };
    assert_eq!(clip.title, "L'accroche");
    assert_eq!((clip.start, clip.end), (0.123456, 1.7));
    assert_eq!(open_engine(&app_data).last_project(), Ok(Some(project)));
}

fn invalid(errors: &[(ClipField, f64, ClipRule)]) -> ProjectError {
    ProjectError::InvalidClip {
        errors: errors
            .iter()
            .map(|(field, value, rule)| ClipFieldError {
                field: *field,
                value: *value,
                rule: rule.clone(),
            })
            .collect(),
    }
}

#[tokio::test]
async fn an_invalid_clip_is_refused_with_the_field_the_value_and_the_rule() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let project = create_project(&engine, dir.path()).await;
    let too_long = ClipRule::WithinSource { duration: 2.0 };

    for (start, end, errors) in [
        (
            -0.1,
            1.0,
            &[(ClipField::Start, -0.1, ClipRule::NotNegative)][..],
        ),
        (1.0, 1.0, &[(ClipField::End, 1.0, ClipRule::AfterStart)]),
        (1.0, 0.5, &[(ClipField::End, 0.5, ClipRule::AfterStart)]),
        (1.0, 2.001, &[(ClipField::End, 2.001, too_long.clone())]),
        (
            -1.0,
            3.0,
            &[
                (ClipField::Start, -1.0, ClipRule::NotNegative),
                (ClipField::End, 3.0, too_long.clone()),
            ],
        ),
        (
            4.0,
            3.0,
            &[
                (ClipField::End, 3.0, ClipRule::AfterStart),
                (ClipField::End, 3.0, too_long.clone()),
            ],
        ),
        (
            f64::INFINITY,
            1.0,
            &[(ClipField::Start, f64::INFINITY, ClipRule::Number)],
        ),
    ] {
        assert_eq!(
            engine.add_clip(&project, draft("Clip", start, end)),
            Err(invalid(errors)),
            "{start} - {end}"
        );
    }
    assert_eq!(engine.last_project().unwrap().unwrap().clips, []);

    // The limits themselves are accepted.
    assert!(engine.add_clip(&project, draft("Tout", 0.0, 2.0)).is_ok());
}

#[tokio::test]
async fn a_clip_without_a_title_is_named_after_its_position() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    let titles = |project: Project| -> Vec<String> {
        project.clips.into_iter().map(|clip| clip.title).collect()
    };

    engine.add_clip(&id, draft("", 0.0, 1.0)).unwrap();
    engine.add_clip(&id, draft("  Le but  ", 0.0, 1.0)).unwrap();
    let project = engine.add_clip(&id, draft("  ", 0.0, 1.0)).unwrap();

    assert_eq!(titles(project), ["Clip 1", "Le but", "Clip 3"]);
}

#[tokio::test]
async fn a_clip_keeps_its_identifier_when_it_is_modified_or_moves_in_the_list() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let project = create_project(&engine, dir.path()).await;
    // The same title and overlapping times are accepted.
    for (start, end) in [(0.0, 1.0), (0.5, 1.5), (0.5, 1.5)] {
        engine
            .add_clip(&project, draft("Le but", start, end))
            .unwrap();
    }
    let clips = engine.last_project().unwrap().unwrap().clips;
    let [first, second, third] = &clips[..] else {
        panic!("{clips:?}")
    };
    assert!(first.id != second.id && second.id != third.id && first.id != third.id);

    engine.delete_clip(&project, &first.id).unwrap();
    let modified = engine
        .update_clip(&project, &third.id, draft("La célébration", 0.25, 2.0))
        .unwrap();

    let expected = Clip {
        id: third.id.clone(),
        title: "La célébration".to_owned(),
        start: 0.25,
        end: 2.0,
        framing: third.framing.clone(),
    };
    assert_eq!(modified.clips, [second.clone(), expected]);
    assert_eq!(open_engine(&app_data).last_project(), Ok(Some(modified)));
}

#[tokio::test]
async fn a_refused_modification_changes_nothing() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    let project = engine.add_clip(&id, draft("Le but", 0.0, 1.0)).unwrap();
    let clip = &project.clips[0].id;

    assert_eq!(
        engine.update_clip(&id, clip, draft("Trop long", 0.0, 9.0)),
        Err(invalid(&[(
            ClipField::End,
            9.0,
            ClipRule::WithinSource { duration: 2.0 }
        )]))
    );
    assert_eq!(
        engine.update_clip(&id, "unknown", draft("Le but", 0.0, 1.0)),
        Err(ProjectError::ClipNotFound)
    );
    assert_eq!(
        engine.delete_clip(&id, "unknown"),
        Err(ProjectError::ClipNotFound)
    );
    assert_eq!(
        engine.delete_clip("unknown", clip),
        Err(ProjectError::ProjectNotFound)
    );
    assert_eq!(engine.last_project(), Ok(Some(project)));
}

#[tokio::test]
async fn a_default_title_is_not_given_twice() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    engine.add_clip(&id, draft("", 0.0, 1.0)).unwrap();
    let project = engine.add_clip(&id, draft("", 0.0, 1.0)).unwrap();
    let [first, second] = &project.clips[..] else {
        panic!("{:?}", project.clips)
    };

    engine.delete_clip(&id, &first.id).unwrap();
    let project = engine.add_clip(&id, draft("", 0.0, 1.0)).unwrap();
    assert_eq!(project.clips[1].title, "Clip 3");

    // Emptying a title gives the one of the position, now free.
    let project = engine
        .update_clip(&id, &second.id, draft("", 0.0, 1.0))
        .unwrap();
    assert_eq!(project.clips[0].title, "Clip 1");
}

#[tokio::test]
async fn a_clip_is_checked_without_being_saved() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    let project = engine.add_clip(&id, draft("Le but", 0.0, 1.0)).unwrap();

    assert_eq!(engine.check_clip(&id, &draft("", 0.5, 1.5)), Ok(()));
    assert_eq!(
        engine.check_clip(&id, &draft("", 1.5, 0.5)),
        Err(invalid(&[(ClipField::End, 0.5, ClipRule::AfterStart)]))
    );
    assert_eq!(
        engine.check_clip("unknown", &draft("", 0.5, 1.5)),
        Err(ProjectError::ProjectNotFound)
    );
    assert_eq!(engine.last_project(), Ok(Some(project)));
}
