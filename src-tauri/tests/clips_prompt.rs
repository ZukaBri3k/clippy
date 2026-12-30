//! Tests du prompt à envoyer à un LLM, qui répond par une liste de clips à importer.

mod common;

use clippy_lib::engine::{ClipRule, ImportMode, ImportRule, ProjectError, clips_prompt};
use common::{create_project, open_engine};
use tempfile::TempDir;

const LINK: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

#[test]
fn the_prompt_starts_with_the_link_of_the_video() {
    for link in [LINK, "  https://www.youtube.com/watch?v=dQw4w9WgXcQ\n"] {
        let prompt = clips_prompt(Some(link));

        let (first_line, rest) = prompt.split_once('\n').unwrap();
        assert_eq!(
            first_line,
            "Vidéo YouTube : https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
        assert!(rest.starts_with("\nTu es monteur de vidéos courtes"));
        assert!(!prompt.contains("COLLE LE LIEN"));
    }
}

#[test]
fn without_a_link_the_prompt_says_where_to_put_it() {
    for link in [None, Some(""), Some("  ")] {
        let prompt = clips_prompt(link);

        assert_eq!(
            prompt.lines().next(),
            Some("Vidéo YouTube : [COLLE LE LIEN ICI]")
        );
    }
}

/// The LLM copies this example: the import must read it.
#[tokio::test]
async fn the_format_asked_to_the_llm_is_the_one_of_the_import() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let id = create_project(&engine, dir.path()).await;
    let prompt = clips_prompt(Some(LINK));
    let start = prompt.find("\n{\n").unwrap();
    let end = prompt.find("\n}\n").unwrap() + 2;

    let refusal = engine.import_clips(&id, &prompt[start..end], ImportMode::Append);

    // Only the times are refused: the test video is much shorter than the example.
    let Err(ProjectError::InvalidImport { errors }) = refusal else {
        panic!("{refusal:?}");
    };
    let clips: Vec<_> = errors.iter().filter_map(|error| error.clip).collect();
    assert!(clips.contains(&1) && clips.contains(&2), "{errors:?}");
    for error in errors {
        assert!(
            matches!(error.rule, ImportRule::Clip(ClipRule::WithinSource { .. })),
            "{error:?}"
        );
    }
}
