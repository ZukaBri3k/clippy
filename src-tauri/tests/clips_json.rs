//! Tests de l'import et de l'export des clips en JSON, écrits à travers la façade du
//! moteur (CA-02 et CA-03).

mod common;

use clippy_lib::engine::{
    ClipDraft, ClipRule, ImportError, ImportField, ImportMode, ImportRule, Project, ProjectError,
};
use common::{create_project, open_engine};
use serde_json::{Value, json};
use tempfile::TempDir;

/// What the user sees of the list.
fn listed(project: &Project) -> Vec<(&str, f64, f64)> {
    let clips = project.clips.iter();
    clips
        .map(|clip| (&clip.title[..], clip.start, clip.end))
        .collect()
}

#[tokio::test]
async fn three_imported_clips_are_listed_and_restored() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let id = create_project(&engine, dir.path()).await;

    // The version is optional, the unknown fields are ignored and clips may overlap.
    let project = engine
        .import_clips(
            &id,
            r#"{
                "source": "https://www.youtube.com/watch?v=abc",
                "model": "un LLM",
                "clips": [
                    { "title": "  L'accroche ", "start": 0, "end": 1.25, "score": 9 },
                    { "start": 0.5, "end": 2 },
                    { "title": " ", "start": 0.123456, "end": 1.7 }
                ]
            }"#,
            ImportMode::Append,
        )
        .unwrap();

    assert_eq!(
        listed(&project),
        [
            ("L'accroche", 0.0, 1.25),
            ("Clip 2", 0.5, 2.0),
            ("Clip 3", 0.123456, 1.7),
        ]
    );
    assert!(project.source.path.ends_with("video.mp4"));
    assert_eq!(
        open_engine(&app_data).last_project(),
        Ok(Some(project.clone()))
    );

    // An imported clip is modified like any other.
    let shorter = ClipDraft {
        title: "Le but".to_owned(),
        start: 0.5,
        end: 1.0,
    };
    let modified = engine
        .update_clip(&id, &project.clips[1].id, shorter)
        .unwrap();
    assert_eq!(listed(&modified)[1], ("Le but", 0.5, 1.0));
}

/// `value` is `None` when the field is missing.
fn error(
    clip: Option<usize>,
    field: ImportField,
    value: Option<Value>,
    rule: impl Into<ImportRule>,
) -> ImportError {
    ImportError {
        clip,
        field,
        value,
        rule: rule.into(),
    }
}

#[tokio::test]
async fn every_error_is_reported_at_once_and_the_list_is_unchanged() {
    use ImportField::{Clip, End, Source, Start, Title, Version};
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    let valid = r#"{ "clips": [{ "title": "Le but", "start": 0, "end": 1 }] }"#;
    let before = engine.import_clips(&id, valid, ImportMode::Append).unwrap();
    let too_long = ClipRule::WithinSource { duration: 2.0 };

    let json = r#"{
        "version": 2,
        "source": 12,
        "clips": [
            { "title": "Valide", "start": 0, "end": 1 },
            { "title": 5, "start": "0:01", "end": 9 },
            { "start": -1, "end": -0.5 },
            { "title": null, "start": 1.5, "end": 1.5 },
            "00:10 - 00:20",
            {}
        ]
    }"#;
    let errors = vec![
        error(
            None,
            Version,
            Some(json!(2)),
            ImportRule::KnownVersion { version: 1 },
        ),
        error(None, Source, Some(json!(12)), ImportRule::Text),
        error(Some(2), Title, Some(json!(5)), ImportRule::Text),
        error(Some(2), Start, Some(json!("0:01")), ClipRule::Number),
        error(Some(2), End, Some(json!(9)), too_long),
        error(Some(3), Start, Some(json!(-1)), ClipRule::NotNegative),
        error(Some(3), End, Some(json!(-0.5)), ClipRule::NotNegative),
        error(Some(4), Title, Some(Value::Null), ImportRule::Text),
        error(Some(4), End, Some(json!(1.5)), ClipRule::AfterStart),
        error(
            Some(5),
            Clip,
            Some(json!("00:10 - 00:20")),
            ImportRule::Object,
        ),
        error(Some(6), Start, None, ClipRule::Number),
        error(Some(6), End, None, ClipRule::Number),
    ];

    for mode in [ImportMode::Append, ImportMode::Replace] {
        assert_eq!(
            engine.import_clips(&id, json, mode),
            Err(ProjectError::InvalidImport {
                errors: errors.clone()
            })
        );
        assert_eq!(engine.last_project(), Ok(Some(before.clone())));
    }
}

#[tokio::test]
async fn only_version_1_is_accepted() {
    use ImportField::Version;
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    let import = |version: &str| {
        let json = format!(r#"{{ "version": {version}, "clips": [] }}"#);
        engine.import_clips(&id, &json, ImportMode::Append)
    };

    assert!(import("1").is_ok());
    for version in [json!(0), json!(2), json!(1.5), json!("1"), Value::Null] {
        assert_eq!(
            import(&version.to_string()),
            Err(ProjectError::InvalidImport {
                errors: vec![error(
                    None,
                    Version,
                    Some(version),
                    ImportRule::KnownVersion { version: 1 }
                )]
            })
        );
    }
}

#[tokio::test]
async fn a_text_that_does_not_hold_a_list_of_clips_is_refused() {
    use ImportField::{Clips, Document};
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    let invalid = |error| ProjectError::InvalidImport {
        errors: vec![error],
    };
    let malformed = |line, column| ProjectError::MalformedImport { line, column };

    for (json, expected) in [
        ("{}", invalid(error(None, Clips, None, ImportRule::List))),
        (
            r#"{ "clips": {} }"#,
            invalid(error(None, Clips, Some(json!({})), ImportRule::List)),
        ),
        (
            "[]",
            invalid(error(None, Document, Some(json!([])), ImportRule::Object)),
        ),
        ("", malformed(1, 0)),
        ("Voici les clips :", malformed(1, 1)),
        // The position counts characters, as a text editor does.
        ("{\n  \"été\": oui }", malformed(2, 10)),
    ] {
        assert_eq!(
            engine.import_clips(&id, json, ImportMode::Append),
            Err(expected),
            "{json}"
        );
    }

    // Some editors start their files with an invisible mark.
    let marked = "\u{feff}{ \"clips\": [] }";
    assert!(engine.import_clips(&id, marked, ImportMode::Append).is_ok());
}

#[tokio::test]
async fn the_imported_clips_are_added_to_the_list_or_replace_it() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    let first = r#"{ "clips": [{ "title": "Le but", "start": 0, "end": 1 }] }"#;
    // The name given to an untitled clip is not the one of another imported clip.
    let second = r#"{ "clips": [
        { "start": 0, "end": 2 },
        { "title": "Clip 2", "start": 1, "end": 2 },
        { "title": "Clip 1", "start": 1, "end": 2 }
    ] }"#;
    let before = engine.import_clips(&id, first, ImportMode::Append).unwrap();

    let added = engine
        .import_clips(&id, second, ImportMode::Append)
        .unwrap();
    assert_eq!(
        listed(&added),
        [
            ("Le but", 0.0, 1.0),
            ("Clip 3", 0.0, 2.0),
            ("Clip 2", 1.0, 2.0),
            ("Clip 1", 1.0, 2.0),
        ]
    );
    assert_eq!(added.clips[0], before.clips[0]);

    let replaced = engine
        .import_clips(&id, second, ImportMode::Replace)
        .unwrap();
    assert_eq!(
        listed(&replaced),
        [
            ("Clip 3", 0.0, 2.0),
            ("Clip 2", 1.0, 2.0),
            ("Clip 1", 1.0, 2.0),
        ]
    );
    assert_eq!(engine.last_project(), Ok(Some(replaced)));
}

#[tokio::test]
async fn exported_clips_only_hold_the_exchange_format_and_are_imported_identically() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    let json = r#"{ "source": "abc", "clips": [
        { "title": "L'été \"à la plage\"", "start": 0.1, "end": 1.123456789 },
        { "start": 0, "end": 2 }
    ] }"#;
    let project = engine.import_clips(&id, json, ImportMode::Append).unwrap();
    let file = dir.path().join("mes clips.json");
    std::fs::write(&file, "ancien contenu").unwrap();

    engine.export_clips(&id, &file).unwrap();

    let exported = engine.read_clips_file(&file).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&exported).unwrap(),
        json!({
            "version": 1,
            "clips": [
                { "title": "L'été \"à la plage\"", "start": 0.1, "end": 1.123456789 },
                { "title": "Clip 2", "start": 0.0, "end": 2.0 },
            ]
        })
    );
    let imported = engine
        .import_clips(&id, &exported, ImportMode::Replace)
        .unwrap();
    assert_eq!(listed(&imported), listed(&project));
}

#[tokio::test]
async fn a_file_that_cannot_be_read_or_written_is_reported() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    let missing = dir.path().join("absent/clips.json");

    // A video is not a text.
    for file in [&missing, &dir.path().join("video.mp4")] {
        assert_eq!(
            engine.read_clips_file(file),
            Err(ProjectError::UnreadableClipsFile)
        );
    }
    std::fs::write(dir.path().join("fichier"), "").unwrap();
    let inside_a_file = dir.path().join("fichier/clips.json");
    assert!(matches!(
        engine.export_clips(&id, &inside_a_file),
        Err(ProjectError::NotExported { .. })
    ));
}
