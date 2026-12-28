//! Tests des sous-titres, écrits à travers la façade du moteur. La transcription est
//! remplacée par des mots horodatés fixes, sauf dans le test du vrai modèle, lancé à la
//! demande. La source est noire : tout ce qui est clair dans un export est du texte.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use clippy_lib::engine::{
    ClipDraft, Dependency, Engine, Export, GenerationError, JobState, Language, Problem, Progress,
    Project, SearchPaths, SubtitleSettings, Transcriber, Transcription, Word,
};
use common::{create_project, files, find_tool, generate, generate_clip, open_engine, write_model};
use tempfile::TempDir;

#[tokio::test]
async fn the_subtitles_are_off_at_first_and_the_choice_is_kept_with_the_project() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let id = create_project(&engine, dir.path()).await;
    let created = engine.last_project().unwrap().unwrap();
    assert_eq!(
        created.render_settings.subtitles,
        SubtitleSettings {
            enabled: false,
            language: Language::French
        }
    );

    let english = SubtitleSettings {
        enabled: true,
        language: Language::English,
    };
    let project = engine.set_subtitles(&id, english).unwrap();

    assert_eq!(project.render_settings.subtitles, english);
    assert_eq!(open_engine(&app_data).last_project(), Ok(Some(project)));
}

/// What a transcriber was given: the sound, as 16-bit samples, and the language.
type Received = Arc<Mutex<Vec<(Vec<i16>, Language)>>>;

/// Answers with the same words whatever the sound is.
struct FixedWords {
    result: Result<Vec<Word>, String>,
    received: Received,
}

impl Transcriber for FixedWords {
    fn transcribe<'a>(&'a self, audio: &'a Path, language: Language) -> Transcription<'a> {
        let samples = Command::new(find_tool("ffmpeg"))
            .args(["-v", "error", "-i"])
            .arg(audio)
            .args(["-f", "s16le", "-ac", "1", "-ar", "16000", "-"])
            .output()
            .unwrap()
            .stdout;
        let samples = samples.as_chunks::<2>().0;
        let samples = samples.iter().map(|s| i16::from_le_bytes(*s)).collect();
        self.received.lock().unwrap().push((samples, language));
        Box::pin(async { self.result.clone() })
    }
}

/// `text` holds one word or more, all spoken from `start` to `end`.
fn word(text: &str, start: f64, end: f64) -> Word {
    Word {
        text: text.to_owned(),
        start,
        end,
    }
}

/// A black video of four seconds, heard only between 1 and 2 s.
fn generate_black(output: PathBuf) -> PathBuf {
    generate(
        "-f lavfi -i color=black:s=270x480:r=30:d=4 -f lavfi -i sine=d=4 \
         -af volume=8,volume=0:enable='lt(t,1)+gte(t,2)' \
         -c:v libx264 -pix_fmt yuv420p -c:a aac",
        output,
    )
}

/// A project with subtitles in French and one clip.
struct Scene {
    engine: Engine,
    project: Project,
    exports: PathBuf,
    received: Received,
    _dir: TempDir,
}

impl Scene {
    async fn new(
        video: impl FnOnce(PathBuf) -> PathBuf,
        (start, end): (f64, f64),
        result: Result<Vec<Word>, String>,
    ) -> Self {
        let received = Received::default();
        let transcriber = FixedWords {
            result,
            received: received.clone(),
        };
        let dir = TempDir::new().unwrap();
        let engine = open_engine(&dir.path().join("data")).with_transcriber(transcriber);
        Self::with_engine(engine, dir, video, (start, end), received).await
    }

    async fn with_engine(
        engine: Engine,
        dir: TempDir,
        video: impl FnOnce(PathBuf) -> PathBuf,
        (start, end): (f64, f64),
        received: Received,
    ) -> Self {
        let video = video(dir.path().join("video.mp4"));
        // The files of the subtitles are written there: FFmpeg gives a meaning to these.
        let exports = dir.path().join("L'été : [100 %], \\ ; 'fin'");
        std::fs::create_dir(&exports).unwrap();
        let id = engine.create_project(&video).await.unwrap().id;
        engine.set_destination(&id, &exports).unwrap();
        let draft = ClipDraft {
            title: "Le but".to_owned(),
            start,
            end,
        };
        engine.add_clip(&id, draft).unwrap();
        let project = set_enabled(&engine, &id, true);
        Self {
            engine,
            project,
            exports,
            received,
            _dir: dir,
        }
    }

    async fn generate(&self) -> Result<Export, GenerationError> {
        generate_clip(&self.engine, &self.project, 0).await
    }
}

fn set_enabled(engine: &Engine, project_id: &str, enabled: bool) -> Project {
    let subtitles = SubtitleSettings {
        enabled,
        language: Language::French,
    };
    engine.set_subtitles(project_id, subtitles).unwrap()
}

/// The text of one image: its limits in pixels of the export, last ones excluded.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Text {
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
    lines: usize,
}

/// Finds the text of each image of an export made from a black video.
fn texts(export: &Path) -> Vec<Option<Text>> {
    decode(export).chunks(1080 * 1920).map(find_text).collect()
}

/// The brightness of every pixel of every image.
fn decode(export: &Path) -> Vec<u8> {
    let output = Command::new(find_tool("ffmpeg"))
        .args(["-v", "error", "-i"])
        .arg(export)
        .args("-map 0:v -vf format=gray -f rawvideo -".split(' '))
        .output()
        .unwrap();
    assert!(output.status.success());
    output.stdout
}

fn find_text(image: &[u8]) -> Option<Text> {
    let rows: Vec<bool> = image
        .chunks(1080)
        .map(|row| row.iter().any(|pixel| *pixel > 128))
        .collect();
    let top = rows.iter().position(|row| *row)?;
    let bottom = rows.iter().rposition(|row| *row)? + 1;
    let inked = |x: &usize| (top..bottom).any(|y| image[y * 1080 + x] > 128);
    // The dots and accents are closer to their letter than two lines are to each other.
    let mut lines = 1;
    let mut blank = 0;
    for row in &rows[top..bottom] {
        if *row {
            lines += usize::from(blank > 25);
            blank = 0;
        } else {
            blank += 1;
        }
    }
    Some(Text {
        left: (0..1080).find(inked)?,
        right: (0..1080).rfind(inked)? + 1,
        top,
        bottom,
        lines,
    })
}

/// The first image of each appearance, and the first one without text after it.
fn appearances(export: &Path) -> Vec<(usize, usize)> {
    let texts = texts(export);
    let mut appearances = Vec::new();
    let mut start = None;
    for (image, text) in texts.iter().chain([&None]).enumerate() {
        match (start, text) {
            (None, Some(_)) => start = Some(image),
            (Some(first), None) => {
                appearances.push((first, image));
                start = None;
            }
            _ => {}
        }
    }
    appearances
}

#[tokio::test]
async fn the_words_are_shown_when_they_are_spoken() {
    // The times start with the clip, not with the source.
    let words = vec![
        word("Bonjour", 0.5, 0.7),
        word("à", 0.7, 0.8),
        word("tous", 0.8, 1.0),
        word("Voilà", 2.0, 2.3),
    ];
    let scene = Scene::new(generate_black, (1.0, 4.0), Ok(words)).await;

    let export = scene.generate().await.unwrap();

    let appearances = appearances(&export.path);
    let [(first, first_end), (second, _)] = appearances[..] else {
        panic!("{appearances:?}")
    };
    assert_eq!((first, second), (15, 60));
    // Readable until the last word is over, but gone long before the next group.
    assert!((30..=45).contains(&first_end), "{first_end}");
    assert_eq!(files(&scene.exports), ["001_le-but.mp4"]);
    assert!(!export.without_speech);
}

#[tokio::test]
async fn only_the_sound_of_the_clip_is_transcribed_in_the_chosen_language() {
    let scene = Scene::new(generate_black, (0.5, 1.75), Ok(vec![])).await;
    let english = SubtitleSettings {
        enabled: true,
        language: Language::English,
    };
    scene
        .engine
        .set_subtitles(&scene.project.id, english)
        .unwrap();

    scene.generate().await.unwrap();

    let received = scene.received.lock().unwrap();
    let [(samples, language)] = &received[..] else {
        panic!("{}", received.len())
    };
    assert_eq!(*language, Language::English);
    // 1.25 s, to within one image. The source is only heard from 1 s, so after 0.5 s here.
    assert!(samples.len().abs_diff(20_000) <= 534, "{}", samples.len());
    let first = samples.iter().position(|s| s.unsigned_abs() > 500).unwrap();
    assert!(first.abs_diff(8_000) <= 640, "{first}");
}

#[tokio::test]
async fn without_subtitles_nothing_is_transcribed_nor_shown() {
    let words = vec![word("Bonjour", 0.0, 1.0)];
    let scene = Scene::new(generate_black, (1.0, 2.0), Ok(words)).await;
    set_enabled(&scene.engine, &scene.project.id, false);

    let export = scene.generate().await.unwrap();

    assert_eq!(appearances(&export.path), []);
    assert!(scene.received.lock().unwrap().is_empty());
    assert!(!export.without_speech);
}

/// Shows words spoken together, and returns their place once the animation is over.
async fn show(spoken: &[&str]) -> Option<Text> {
    let words = spoken.iter().map(|text| word(text, 0.0, 0.5)).collect();
    let scene = Scene::new(generate_black, (0.0, 0.5), Ok(words)).await;
    let export = scene.generate().await.unwrap().path;
    texts(&export)[14]
}

#[tokio::test]
async fn the_text_fits_on_two_lines_within_the_margins() {
    let short = show(&["Oui"]).await.unwrap();
    assert_eq!(short.lines, 1);

    for spoken in [
        &["Pourquoi", "personne", "n'en", "parle"][..],
        &["WWWWWWWWWW", "WWWWWWWWWW"],
        &["anticonstitutionnellement"],
        &["https://www.exemple.fr/une-adresse-sans-aucun-espace-ni-fin"],
        &["ÀÉÊÇŒ", "ÀÉÊÇŒ", "ÀÉÊÇŒ", "ÀÉÊÇŒ"],
    ] {
        let text = show(spoken).await.unwrap();
        assert!(text.lines <= 2, "{spoken:?} : {text:?}");
        // 8 % of the width on each side, 20 % of the height below.
        assert!(
            text.left >= 86 && text.right <= 994,
            "{spoken:?} : {text:?}"
        );
        assert!(
            text.bottom <= 1536 && text.top > 1200,
            "{spoken:?} : {text:?}"
        );
        let centre = (text.left + text.right) / 2;
        assert!(centre.abs_diff(540) <= 12, "{spoken:?} : {text:?}");
    }
}

#[tokio::test]
async fn the_text_has_an_outline_that_contrasts_with_the_image() {
    let white = |output| {
        generate(
            "-f lavfi -i color=white:s=270x480:r=30:d=1 -f lavfi -i sine=d=1 \
             -c:v libx264 -pix_fmt yuv420p -c:a aac",
            output,
        )
    };
    let words = vec![word("Bonjour", 0.0, 1.0)];
    let scene = Scene::new(white, (0.0, 1.0), Ok(words)).await;

    let export = scene.generate().await.unwrap().path;

    let pixels = decode(&export);
    let image = pixels.chunks(1080 * 1920).nth(15).unwrap();
    let dark = image.iter().filter(|pixel| **pixel < 50).count();
    assert!(dark > 5_000, "{dark}");
}

#[tokio::test]
async fn a_group_appears_with_an_animation() {
    let words = vec![word("Bonjour", 0.5, 1.5)];
    let scene = Scene::new(generate_black, (0.0, 2.0), Ok(words)).await;

    let export = scene.generate().await.unwrap().path;

    let texts = texts(&export);
    assert_eq!(texts[14], None);
    let width = |image: usize| texts[image].map(|text| text.right - text.left).unwrap();
    assert!(width(15) < width(17), "{} {}", width(15), width(17));
    assert!(width(17) < width(25), "{} {}", width(17), width(25));
    assert_eq!(width(25), width(35));
}

#[tokio::test]
async fn an_isolated_punctuation_mark_joins_its_word() {
    // Glued to the word, the mark takes the same place as if it had been written with it.
    let joined = show(&["Quoi\u{a0}!"]).await;
    assert!(joined.is_some());
    assert_eq!(show(&["Quoi", "!"]).await, joined);
    assert_eq!(show(&["Quoi", ","]).await, show(&["Quoi,"]).await);
    assert_eq!(
        show(&["«", "Quoi", "»"]).await,
        show(&["«\u{a0}Quoi\u{a0}»"]).await
    );

    // It does not count as a word either, nor start a group: the five words make two.
    let words = vec![
        word("Il", 0.0, 0.2),
        word("a", 0.2, 0.4),
        word("dit", 0.4, 0.6),
        word("oui", 0.6, 0.8),
        word(",", 0.8, 0.8),
        word("hier", 2.0, 2.4),
        word(".", 3.2, 3.2),
    ];
    let scene = Scene::new(generate_black, (0.0, 4.0), Ok(words)).await;
    let export = scene.generate().await.unwrap().path;
    let appearances = appearances(&export);
    assert_eq!(appearances.len(), 2, "{appearances:?}");
    assert_eq!(appearances[1].0, 60);
}

#[tokio::test]
async fn the_characters_of_the_subtitle_format_are_shown_as_they_are() {
    let width = |text: Option<Text>| text.map_or(0, |text| text.right - text.left);
    // Between braces, ASS expects commands, which are not shown.
    let plain = width(show(&["abc"]).await);
    let braces = show(&["{abc}"]).await;
    assert!(width(braces) > plain + 40, "{braces:?}");
    let command = show(&["{\\fs20}abc"]).await;
    assert!(width(command) > width(braces), "{command:?}");

    // A backslash followed by N would start a new line.
    let backslash = show(&["a\\Nb"]).await.unwrap();
    assert_eq!(backslash.lines, 1);
    assert!(width(Some(backslash)) > width(show(&["aNb"]).await) + 15);

    // A line break inside a word would end the subtitle.
    assert_eq!(show(&["a\nb,c"]).await, show(&["a b,c"]).await);
}

#[tokio::test]
async fn a_clip_without_speech_is_exported_with_a_warning() {
    // Whisper also describes the sounds, and invents credits when it hears nothing.
    for words in [
        vec![],
        vec![word("...", 0.0, 1.0)],
        vec![word("[Musique", 0.0, 0.5), word("douce]", 0.5, 1.0)],
        vec![word("(rires)", 0.0, 0.5), word("♪", 0.5, 1.0)],
        vec![
            word("(Rires", 0.0, 0.5),
            word("et", 0.5, 0.5),
            word("bruits)", 0.5, 1.0),
        ],
        vec![word("Thank", 0.0, 6.8), word("you.", 6.8, 15.0)],
        vec![
            word("Sous-titrage", 0.0, 0.3),
            word("Société", 0.3, 0.6),
            word("Radio-Canada", 0.6, 1.0),
        ],
    ] {
        let scene = Scene::new(generate_black, (0.0, 1.0), Ok(words.clone())).await;

        let export = scene.generate().await.unwrap();

        assert!(export.without_speech, "{words:?}");
        assert_eq!(appearances(&export.path), [], "{words:?}");
        assert_eq!(files(&scene.exports), ["001_le-but.mp4"]);
    }
    // What is said between parentheses is still speech.
    assert!(show(&["(sauf", "moi)"]).await.is_some());
}

/// Whisper sometimes gives the same time to several words in a row, after a silence.
#[tokio::test]
async fn words_without_duration_stay_long_enough_to_be_read() {
    let mut words: Vec<Word> = "J'aime pas qu'on parle de mon physique comme ça"
        .split(' ')
        .map(|text| word(text, 1.0, 1.0))
        .collect();
    words.push(word("Voilà.", 1.0, 1.0));
    let scene = Scene::new(generate_black, (0.0, 3.0), Ok(words)).await;

    let export = scene.generate().await.unwrap().path;

    // The groups follow each other, so they are told apart by their width.
    let widths: Vec<usize> = texts(&export)
        .iter()
        .map(|text| text.map_or(0, |text| text.right - text.left))
        .collect();
    assert_eq!(widths.iter().position(|width| *width > 0), Some(30));
    let steady = widths
        .chunk_by(|a, b| a == b)
        .filter(|images| images[0] > 0);
    let shown = steady.filter(|images| images.len() >= 3).count();
    assert_eq!(shown, 3, "{widths:?}");
}

#[tokio::test]
async fn the_transcription_is_a_step_of_the_progress() {
    let words = vec![word("Bonjour", 0.0, 1.0)];
    let scene = Scene::new(generate_black, (0.0, 1.0), Ok(words)).await;
    let steps = async || {
        let mut jobs = scene.engine.jobs();
        jobs.mark_unchanged();
        let mut steps = Vec::new();
        let follow = async {
            loop {
                jobs.changed().await.unwrap();
                steps.push(match &jobs.borrow_and_update()[0].state {
                    JobState::Waiting => continue,
                    JobState::Running { progress } => match progress {
                        Progress::Preparation => continue,
                        Progress::Transcription => "transcription",
                        Progress::Rendering { .. } => "rendering",
                        Progress::Verification => "verification",
                    },
                    _ => break,
                });
            }
        };
        let (export, ()) = tokio::join!(scene.generate(), follow);
        export.unwrap();
        steps.dedup();
        steps
    };

    let all = ["transcription", "rendering", "verification"];
    assert_eq!(steps().await, all);
    set_enabled(&scene.engine, &scene.project.id, false);
    assert_eq!(steps().await, all[1..]);
}

#[tokio::test]
async fn a_failed_transcription_leaves_no_file_and_gives_its_report() {
    let failure = Err("mémoire insuffisante".to_owned());
    let scene = Scene::new(generate_black, (0.0, 1.0), failure).await;

    assert_eq!(
        scene.generate().await,
        Err(GenerationError::TranscriptionFailed {
            log: "mémoire insuffisante".to_owned()
        })
    );
    assert_eq!(files(&scene.exports), Vec::<String>::new());
    let jobs = scene.engine.jobs().borrow().clone();
    let JobState::Failed { log, .. } = &jobs[0].state else {
        panic!("{jobs:?}")
    };
    assert!(log.contains("Étape : transcription"), "{log}");
    assert!(log.contains("mémoire insuffisante"), "{log}");
}

#[tokio::test]
async fn every_group_of_a_very_dense_clip_is_shown() {
    let words = vec![word("mot", 0.0, 0.0); 23];
    let scene = Scene::new(generate_black, (0.0, 2.0), Ok(words)).await;

    let export = scene.generate().await.unwrap().path;

    // Six groups, which all start small.
    let widths: Vec<usize> = texts(&export)
        .iter()
        .map(|text| text.map_or(0, |text| text.right - text.left))
        .collect();
    let starts = widths.windows(2).filter(|pair| pair[1] < pair[0]).count();
    assert_eq!(starts, 5, "{widths:?}");
}

/// An engine whose FFmpeg is the reference one, but whose `whisper` filter only writes this.
fn engine_with_whisper_output(dir: &Path, output: &str) -> Engine {
    std::fs::write(dir.join("output"), output).unwrap();
    let script = format!(
        r#"#!/bin/sh
case "$*" in
  *whisper=model=*)
    for argument in "$@"; do
      case "$argument" in *.wav) cp '{}' "${{argument%.wav}}.json" ;; esac
    done ;;
  *) exec '{}' "$@" ;;
esac
"#,
        dir.join("output").display(),
        find_tool("ffmpeg").display()
    );
    let search = SearchPaths {
        known_dirs: vec![dir.to_owned()],
        default_whisper_model: Some(write_model(dir, 51866)),
        ..SearchPaths::default()
    };
    install(dir, &script);
    Engine::open(dir.join("data"), search)
}

/// Installs this script as FFmpeg, next to the reference FFprobe.
fn install(dir: &Path, script: &str) {
    let path = dir.join("ffmpeg");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(find_tool("ffprobe"), dir.join("ffprobe")).unwrap();
}

/// FFmpeg does not escape the text it writes in its JSON.
#[tokio::test]
async fn quotes_and_backslashes_do_not_prevent_the_transcription() {
    let dir = TempDir::new().unwrap();
    let output = r#"{"start":500,"end":700,"text":""That","language":"fr"}
{"start":700,"end":900,"text":"is\fine."","language":"fr"}
{"start":2000,"end":2400,"text":"Oui"}
"#;
    let engine = engine_with_whisper_output(dir.path(), output);
    let scene =
        Scene::with_engine(engine, dir, generate_black, (0.0, 3.0), Received::default()).await;

    let export = scene.generate().await.unwrap();

    let appearances = appearances(&export.path);
    assert_eq!(appearances.len(), 2, "{appearances:?}");
    assert_eq!((appearances[0].0, appearances[1].0), (15, 60));
}

/// Whisper invents a sentence over a silence. The title of the source must not be taken
/// for its sound.
#[tokio::test]
async fn a_silent_clip_is_not_transcribed() {
    let silent = |output| {
        generate(
            "-f lavfi -i color=black:s=270x480:r=30:d=1 -f lavfi -i anullsrc -shortest \
             -metadata title=Open.data.et.autres.mots -c:v libx264 -pix_fmt yuv420p -c:a aac",
            output,
        )
    };
    let dir = TempDir::new().unwrap();
    let output = r#"{"start":0,"end":900,"text":"Merci.","language":"fr"}"#;
    let engine = engine_with_whisper_output(dir.path(), output);
    let scene = Scene::with_engine(engine, dir, silent, (0.0, 1.0), Received::default()).await;

    let export = scene.generate().await.unwrap();

    assert!(export.without_speech);
}

/// Whisper makes the last word last until the next one, even after a long laugh.
#[tokio::test]
async fn a_word_does_not_stay_during_a_long_silence() {
    let words = vec![word("Voilà", 0.0, 3.5), word("Ensuite", 3.5, 3.9)];
    let scene = Scene::new(generate_black, (0.0, 4.0), Ok(words)).await;

    let export = scene.generate().await.unwrap().path;

    let appearances = appearances(&export);
    let [(0, first_end), (105, _)] = appearances[..] else {
        panic!("{appearances:?}")
    };
    assert!((30..=60).contains(&first_end), "{first_end}");
}

/// The number of times the voice was transcribed.
fn transcriptions(scene: &Scene) -> usize {
    scene.received.lock().unwrap().len()
}

#[tokio::test]
async fn an_srt_that_covers_a_part_of_the_clip_replaces_the_transcription() {
    let words = vec![word("Transcription", 2.0, 2.5)];
    let scene = Scene::new(generate_black, (1.0, 4.0), Ok(words)).await;
    let srt = "1\n00:00:01,500 --> 00:00:02,000\nBonjour\n";
    let import = |text| scene.engine.import_transcript(&scene.project.id, text);
    let transcript = import(srt).unwrap().transcript.unwrap();

    let export = scene.generate().await.unwrap();

    // The times of the SRT start with the source, those of the subtitles with the clip.
    let shown = appearances(&export.path);
    let [(15, end)] = shown[..] else {
        panic!("{shown:?}")
    };
    assert!((30..=45).contains(&end), "{end}");
    assert_eq!(transcriptions(&scene), 0);
    assert!(!export.approximate_subtitles);
    let used = scene.engine.jobs().borrow()[0].transcript_id.clone();
    assert_eq!(used, Some(transcript.id));

    // This one stops just before the clip.
    import("1\n00:00:00,000 --> 00:00:01,000\nBonjour\n").unwrap();
    let export = scene.generate().await.unwrap();
    assert_eq!(appearances(&export.path)[0].0, 60);
    assert_eq!(transcriptions(&scene), 1);
}

#[tokio::test]
async fn only_the_words_of_the_srt_spoken_during_the_clip_are_shown() {
    let expected = show(&["ef", "gh"]).await;
    let scene = Scene::new(generate_black, (1.0, 1.5), Ok(vec![])).await;
    let srt = "1\n00:00:00,500 --> 00:00:01,500\nab cd ef gh\n\n\
               2\n00:00:01,500 --> 00:00:02,000\nij\n";
    let id = &scene.project.id;
    scene.engine.import_transcript(id, srt).unwrap();

    let export = scene.generate().await.unwrap().path;

    assert_eq!(texts(&export)[14], expected);
}

/// The text of an SRT can stay long after it was said, or be spoken very slowly.
#[tokio::test]
async fn an_srt_entry_longer_than_its_words_covers_the_clip_until_its_end() {
    let words = vec![word("Transcription", 0.0, 0.5)];
    let scene = Scene::new(generate_black, (2.5, 3.5), Ok(words)).await;
    let id = &scene.project.id;
    for text in ["Oui", "Bonjour à tous"] {
        let srt = format!("1\n00:00:00,000 --> 00:00:04,000\n{text}\n");
        scene.engine.import_transcript(id, &srt).unwrap();

        let export = scene.generate().await.unwrap();

        let shown = appearances(&export.path);
        // A word mostly spoken before the clip is left out.
        assert!(matches!(shown[..], [(0..=6, 30)]), "{text} : {shown:?}");
    }
    assert_eq!(transcriptions(&scene), 0);
}

#[tokio::test]
async fn the_text_is_chosen_for_each_clip_of_a_batch() {
    let words = vec![word("Transcription", 0.5, 1.0)];
    let scene = Scene::new(generate_black, (0.0, 1.0), Ok(words)).await;
    let id = &scene.project.id;
    let srt = "1\n00:00:00,000 --> 00:00:01,000\nBonjour\n";
    scene.engine.import_transcript(id, srt).unwrap();
    let draft = ClipDraft {
        title: "La suite".to_owned(),
        start: 1.0,
        end: 2.0,
    };
    let project = scene.engine.add_clip(id, draft).unwrap();
    let clips: Vec<String> = project.clips.iter().map(|clip| clip.id.clone()).collect();

    scene.engine.generate_clips(id, &clips).await.unwrap();

    let first = |name| appearances(&scene.exports.join(name))[0].0;
    assert_eq!(first("001_le-but.mp4"), 0);
    assert_eq!(first("002_la-suite.mp4"), 15);
    assert_eq!(transcriptions(&scene), 1);
}

/// A pasted text is only precise to the second.
#[tokio::test]
async fn a_pasted_transcript_gives_way_to_the_transcription() {
    let words = vec![word("Transcription", 2.0, 2.5)];
    let scene = Scene::new(generate_black, (0.0, 4.0), Ok(words)).await;
    let id = &scene.project.id;
    scene.engine.import_transcript(id, "0:01 Bonjour").unwrap();

    let export = scene.generate().await.unwrap();

    assert_eq!(appearances(&export.path)[0].0, 60);
    assert_eq!(transcriptions(&scene), 1);
    assert!(!export.approximate_subtitles);
}

#[tokio::test]
async fn without_transcription_the_transcript_is_used_where_it_covers_the_clip() {
    let without_model = SearchPaths {
        default_whisper_model: None,
        ..SearchPaths::system()
    };
    let dir = TempDir::new().unwrap();
    let engine = Engine::open(dir.path().join("data"), without_model);
    let received = Received::default();
    let scene = Scene::with_engine(engine, dir, generate_black, (1.0, 4.0), received).await;
    let id = &scene.project.id;

    for (text, approximate) in [
        ("0:02 Bonjour", true),
        ("1\n00:00:02,000 --> 00:00:02,500\nBonjour\n", false),
    ] {
        scene.engine.import_transcript(id, text).unwrap();
        let export = scene.generate().await.unwrap();
        assert_eq!(export.approximate_subtitles, approximate, "{text}");
        assert_eq!(appearances(&export.path)[0].0, 30, "{text}");
    }

    // One clip that is not covered is enough to refuse them all.
    let draft = ClipDraft {
        title: "Sans texte".to_owned(),
        start: 0.0,
        end: 1.0,
    };
    let project = scene.engine.add_clip(id, draft).unwrap();
    let clips: Vec<String> = project.clips.iter().map(|clip| clip.id.clone()).collect();
    let before = files(&scene.exports);
    assert_eq!(
        scene.engine.generate_clips(id, &clips).await,
        Err(GenerationError::SubtitlesUnavailable {
            dependency: Dependency::WhisperModel,
            problem: Problem::NotChosen,
        })
    );
    assert_eq!(files(&scene.exports), before);
}

#[tokio::test]
async fn a_source_without_sound_can_have_the_subtitles_of_its_transcript() {
    let silent = |output| {
        generate(
            "-f lavfi -i color=black:s=270x480:r=30:d=2 -c:v libx264 -pix_fmt yuv420p",
            output,
        )
    };
    let scene = Scene::new(silent, (0.0, 2.0), Ok(vec![])).await;
    let id = &scene.project.id;
    scene.engine.import_transcript(id, "0:01 Bonjour").unwrap();

    let export = scene.generate().await.unwrap();

    assert_eq!(appearances(&export.path)[0].0, 30);
    assert!(export.approximate_subtitles);
}

/// The clip is refused with this error, but can be generated without subtitles.
async fn assert_refused(scene: &Scene, expected: GenerationError) {
    assert_eq!(scene.generate().await, Err(expected));
    assert_eq!(*scene.engine.jobs().borrow(), [], "a clip was launched");

    set_enabled(&scene.engine, &scene.project.id, false);
    scene.generate().await.unwrap();
}

#[tokio::test]
async fn subtitles_that_cannot_be_made_are_refused_but_the_clip_can_go_without() {
    let silent = |output| {
        generate(
            "-f lavfi -i color=black:s=270x480:r=30:d=1 -c:v libx264 -pix_fmt yuv420p",
            output,
        )
    };
    let words = vec![word("Bonjour", 0.0, 0.5)];
    let scene = Scene::new(silent, (0.0, 0.5), Ok(words)).await;
    assert_refused(&scene, GenerationError::SourceWithoutSound).await;

    let without_model = SearchPaths {
        default_whisper_model: None,
        ..SearchPaths::system()
    };
    let without_ass = |dir: &Path| {
        // The reference FFmpeg, which hides this filter.
        let script = format!(
            "#!/bin/sh\ncase \"$*\" in *-filters*) echo ' .. whisper A->A' ;; *) exec '{}' \"$@\" ;; esac\n",
            find_tool("ffmpeg").display()
        );
        install(dir, &script);
        SearchPaths {
            known_dirs: vec![dir.to_owned()],
            ..without_model.clone()
        }
    };
    let dir = TempDir::new().unwrap();
    let search = without_ass(dir.path());
    for (search, dependency, problem) in [
        (
            without_model.clone(),
            Dependency::WhisperModel,
            Problem::NotChosen,
        ),
        (search, Dependency::AssFilter, Problem::NotIncluded),
    ] {
        let dir = TempDir::new().unwrap();
        let engine = Engine::open(dir.path().join("data"), search);
        let received = Received::default();
        let scene = Scene::with_engine(engine, dir, generate_black, (0.0, 0.5), received).await;
        let expected = GenerationError::SubtitlesUnavailable {
            dependency,
            problem,
        };
        assert_refused(&scene, expected).await;
    }
}

/// `pnpm test --test subtitles -- --ignored`: needs the model of the `models/` folder, and
/// the French voice of macOS.
#[tokio::test]
#[ignore = "uses the real Whisper model"]
async fn the_real_model_transcribes_french_and_shows_nothing_over_a_silence() {
    // Two seconds of silence, a sentence, then two seconds of silence.
    let spoken = |output: PathBuf| {
        let voice = output.with_extension("aiff");
        let said = Command::new("say")
            .args(["-v", "Thomas", "-o"])
            .arg(&voice)
            .arg("Bonjour à tous, voici une vidéo très intéressante sur les baleines.")
            .status()
            .unwrap();
        assert!(said.success());
        generate(
            &format!(
                "-f lavfi -i color=black:s=270x480:r=30:d=12 -i {} -af adelay=2000,apad \
                 -shortest -c:v libx264 -pix_fmt yuv420p -c:a aac",
                voice.display()
            ),
            output,
        )
    };
    let dir = TempDir::new().unwrap();
    let mut search = SearchPaths::system();
    if let Some(model) = std::env::var_os("CLIPPY_WHISPER_MODEL") {
        search.default_whisper_model = Some(model.into());
    }
    let engine = Engine::open(dir.path().join("data"), search);
    let received = Received::default();
    let scene = Scene::with_engine(engine, dir, spoken, (1.0, 7.0), received).await;

    let export = scene.generate().await.unwrap();

    assert!(!export.without_speech);
    let appearances = appearances(&export.path);
    let first = appearances.first().expect("aucun texte").0;
    // The voice starts one second after the clip.
    assert!((15..=45).contains(&first), "{appearances:?}");

    let silence = ClipDraft {
        title: "Silence".to_owned(),
        start: 0.0,
        end: 1.5,
    };
    let project = scene.engine.add_clip(&scene.project.id, silence).unwrap();
    for language in [Language::French, Language::English] {
        let subtitles = SubtitleSettings {
            enabled: true,
            language,
        };
        scene.engine.set_subtitles(&project.id, subtitles).unwrap();
        let export = generate_clip(&scene.engine, &project, 1).await.unwrap();
        assert!(export.without_speech, "{language:?}");
    }
}
