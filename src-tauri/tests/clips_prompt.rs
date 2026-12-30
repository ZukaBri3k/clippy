//! Tests du prompt à envoyer à un LLM, qui répond par une liste de clips à importer.

mod common;

use clippy_lib::engine::{ClipRule, ImportMode, ImportRule, Platform, ProjectError, clips_prompt};
use common::{create_project, open_engine};
use tempfile::TempDir;

const LINK: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
const ALL: [Platform; 3] = [
    Platform::TikTok,
    Platform::Instagram,
    Platform::YoutubeShorts,
];

#[test]
fn the_prompt_starts_with_the_link_of_the_video() {
    for link in [LINK, "  https://www.youtube.com/watch?v=dQw4w9WgXcQ\n"] {
        let prompt = clips_prompt(Some(link), &ALL);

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
        let prompt = clips_prompt(link, &ALL);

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
    let prompt = clips_prompt(Some(LINK), &ALL);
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

/// The lines that ask for a text to publish.
fn blocks(prompt: &str) -> Vec<&str> {
    let lines = prompt.lines();
    lines
        .filter_map(|line| line.strip_prefix("- À publier sur "))
        .map(|line| line.split(" : ").next().unwrap())
        .collect()
}

#[test]
fn the_prompt_only_asks_for_the_chosen_platforms() {
    use Platform::{Instagram, TikTok, YoutubeShorts};
    let cases: [(&[Platform], &[&str], &str); 7] = [
        (&[TikTok], &["TikTok"], "exactement 5 hashtags"),
        (&[Instagram], &["Instagram"], "exactement 5 hashtags"),
        (
            &[YoutubeShorts],
            &["YouTube Shorts"],
            "exactement 15 hashtags",
        ),
        (
            &[TikTok, Instagram],
            &["TikTok et Instagram"],
            "exactement 5 hashtags",
        ),
        (
            &[TikTok, YoutubeShorts],
            &["TikTok", "YouTube Shorts"],
            "exactement 15 hashtags",
        ),
        (
            &[Instagram, YoutubeShorts],
            &["Instagram", "YouTube Shorts"],
            "exactement 15 hashtags",
        ),
        (
            &ALL,
            &["TikTok et Instagram", "YouTube Shorts"],
            "exactement 15 hashtags",
        ),
    ];
    for (platforms, expected, hashtags) in cases {
        let prompt = clips_prompt(Some(LINK), platforms);

        assert_eq!(blocks(&prompt), expected, "{platforms:?}");
        assert!(prompt.contains(hashtags), "{platforms:?}");
        for (platform, name) in ALL.iter().zip(["TikTok et", "Instagram", "YouTube Shorts"]) {
            if !platforms.contains(platform) {
                assert!(!prompt.contains(name), "{platforms:?} : {name}");
            }
        }
        // Nothing is left to fill in.
        assert!(!prompt.contains("{{"), "{platforms:?}");
    }
}

#[test]
fn the_order_of_the_choice_does_not_change_the_prompt() {
    let reversed = [
        Platform::YoutubeShorts,
        Platform::Instagram,
        Platform::TikTok,
    ];

    assert_eq!(clips_prompt(None, &reversed), clips_prompt(None, &ALL));
}

/// Without any platform there would be nothing to publish.
#[test]
fn no_platform_means_all_of_them() {
    assert_eq!(clips_prompt(None, &[]), clips_prompt(None, &ALL));
}
