//! Tests du transcript fourni par l'utilisateur, écrits à travers la façade du moteur : sa
//! lecture et son enregistrement avec le projet. Son utilisation est testée avec les
//! sous-titres.

mod common;

use clippy_lib::engine::{Engine, IgnoredLine, ProjectError, Transcript, TranscriptFormat};
use common::{create_project, open_engine};
use tempfile::TempDir;

/// A project without transcript.
struct Scene {
    engine: Engine,
    id: String,
    dir: TempDir,
}

impl Scene {
    async fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let engine = open_engine(&dir.path().join("data"));
        let id = create_project(&engine, dir.path()).await;
        Self { engine, id, dir }
    }

    fn import(&self, text: &str) -> Transcript {
        let project = self.engine.import_transcript(&self.id, text).unwrap();
        project.transcript.unwrap()
    }
}

/// The text of each entry with its start and its end.
fn entries(transcript: &Transcript) -> Vec<(f64, Option<f64>, &str)> {
    let entries = transcript.entries.iter();
    entries
        .map(|entry| (entry.start, entry.end, &*entry.text))
        .collect()
}

#[tokio::test]
async fn an_srt_is_kept_with_the_project() {
    let scene = Scene::new().await;
    assert_eq!(
        scene.engine.last_project().unwrap().unwrap().transcript,
        None
    );

    let transcript = scene.import(
        "1\n00:00:01,500 --> 00:00:03,000\nBonjour à tous,\nbienvenue.\n\n\
         2\n01:02:03,250 --> 01:02:04,000\nÀ demain !\n",
    );

    assert_eq!(transcript.format, TranscriptFormat::Srt);
    assert_eq!(
        entries(&transcript),
        [
            (1.5, Some(3.0), "Bonjour à tous, bienvenue."),
            (3723.25, Some(3724.0), "À demain !"),
        ]
    );
    assert_eq!(transcript.ignored, []);
    let reopened = open_engine(&scene.dir.path().join("data"));
    let project = reopened.last_project().unwrap().unwrap();
    assert_eq!(project.transcript, Some(transcript));
}

fn ignored(transcript: &Transcript) -> Vec<(usize, &str)> {
    let lines = transcript.ignored.iter();
    lines.map(|line| (line.line, &*line.text)).collect()
}

#[tokio::test]
async fn the_srt_entries_that_overlap_are_cut_and_those_without_end_stop_at_the_next_one() {
    let scene = Scene::new().await;

    let transcript = scene.import(
        "1\n00:00:01,000 --> 00:00:05,000\nUn\n\n\
         2\n00:00:04,000 -->\nDeux\n\n\
         4\n00:00:09,000 -->\nQuatre\n\n\
         3\n00:00:06,000 --> 00:00:07,000\nTrois\n",
    );

    assert_eq!(
        entries(&transcript),
        [
            (1.0, Some(4.0), "Un"),
            (4.0, Some(6.0), "Deux"),
            (6.0, Some(7.0), "Trois"),
            (9.0, None, "Quatre"),
        ]
    );

    // Two people who speak at the same time: nothing is lost.
    let together = scene.import(
        "1\n00:00:01,000 --> 00:00:02,000\n- Oui !\n\n2\n00:00:01,000 --> 00:00:03,000\n- Non !\n",
    );
    assert_eq!(entries(&together), [(1.0, Some(3.0), "Oui ! Non !")]);
}

#[tokio::test]
async fn the_lines_of_an_srt_that_are_not_understood_are_listed_with_their_position() {
    let scene = Scene::new().await;

    let transcript = scene.import(
        "Traduit par Léa\n\n\
         1\n00:00:01,000 --> 00:00:02,000\nUn\n\n\
         2\n00:00:03,000 -> 00:00:04,000\nDeux\n\n\
         3\n00:00:06,000 --> 00:00:05,000\nTrois\n\n\
         4\n00:00:07,000 --> 00:00:08,000\n2024\n\n\
         5\n00:75:00,000 --> 00:76:00,000\nCinq\n\
         6\n00:00:09,000 --> 00:00:10,000\nSix\n",
    );

    assert_eq!(
        entries(&transcript),
        [
            (1.0, Some(2.0), "Un"),
            (7.0, Some(8.0), "2024"),
            (9.0, Some(10.0), "Six"),
        ]
    );
    assert_eq!(
        ignored(&transcript),
        [
            (1, "Traduit par Léa"),
            (8, "00:00:03,000 -> 00:00:04,000"),
            (9, "Deux"),
            (12, "00:00:06,000 --> 00:00:05,000"),
            (13, "Trois"),
            (20, "00:75:00,000 --> 00:76:00,000"),
            (21, "Cinq"),
        ]
    );
}

#[tokio::test]
async fn an_srt_without_any_right_arrow_is_not_taken_for_a_pasted_text() {
    let scene = Scene::new().await;

    let result = scene.engine.import_transcript(
        &scene.id,
        "1\n00:00:01,000 -> 00:00:02,000\nUn\n\n2\n00:00:03,000 -> 00:00:04,000\nDeux\n",
    );

    let Err(ProjectError::NoTranscriptEntry { ignored }) = result else {
        panic!("{result:?}")
    };
    let lines: Vec<usize> = ignored.iter().map(|line| line.line).collect();
    assert_eq!(lines, [2, 3, 6, 7]);
}

#[tokio::test]
async fn the_usual_variants_of_srt_are_understood() {
    let scene = Scene::new().await;

    // Windows line ends, formatting, position, points instead of commas, no number.
    let transcript = scene.import(
        "\u{feff}1\r\n00:00:01.5 --> 00:00:03.250 X1:100 X2:200\r\n\
         {\\an8}<i>Bonjour</i> <font color=\"#fff\">à tous</font> <3\r\n\r\n\
         0:00:04,000 --> 0:00:05,000\r\n<b></b>\r\n\r\n\
         0:00:06,000 --> 0:00:07,000\r\nFin\r\n",
    );

    assert_eq!(
        entries(&transcript),
        [
            (1.5, Some(3.25), "Bonjour à tous <3"),
            (6.0, Some(7.0), "Fin"),
        ]
    );
    assert_eq!(ignored(&transcript), []);
}

#[tokio::test]
async fn a_pasted_text_has_its_times_on_the_same_line_or_on_the_line_before() {
    let scene = Scene::new().await;

    let transcript = scene.import(
        "0:00 Bonjour à tous\n\
         0:07\nbienvenue\ndans cette vidéo\n\n\
         [1:15] - On commence\n\
         59:59\tPresque\n\
         1:02:03\nÀ demain\n",
    );

    assert_eq!(transcript.format, TranscriptFormat::TimedText);
    assert_eq!(
        entries(&transcript),
        [
            (0.0, Some(7.0), "Bonjour à tous"),
            (7.0, Some(75.0), "bienvenue dans cette vidéo"),
            (75.0, Some(3599.0), "On commence"),
            (3599.0, Some(3723.0), "Presque"),
            (3723.0, None, "À demain"),
        ]
    );
    assert_eq!(ignored(&transcript), []);
}

/// YouTube also gives the time in words, for the screen readers.
#[tokio::test]
async fn the_times_in_words_of_youtube_are_not_part_of_the_text() {
    let scene = Scene::new().await;

    let transcript = scene.import(
        "0:05\n5 secondes\nBonjour\n1:02:01\n1 heure, 2 minutes et 1 seconde\n\
         10 secondes de pause\n1:02:09\n1 hour, 2 minutes, 9 seconds\nBye\n",
    );

    assert_eq!(
        entries(&transcript),
        [
            (5.0, Some(3721.0), "Bonjour"),
            (3721.0, Some(3729.0), "10 secondes de pause"),
            (3729.0, None, "Bye"),
        ]
    );
}

/// What a copy from the transcript of YouTube really gives: nothing separates the time, the
/// time in words and the text.
#[tokio::test]
async fn the_times_of_youtube_can_be_stuck_to_the_text() {
    let scene = Scene::new().await;

    let transcript = scene.import(
        "0:000 secondeYo tout le monde, bienvenue sur ce nouveau vlog.\n\
         0:011 secondesi tu veux\n\
         0:077 secondesN'hésitez pas à liker\n\
         1:001 minute24 heures avec la boiserie\n\
         1:051 minute et 5 secondesOn va se régaler\n\
         12:1012 minutes et 10 secondes10 trucs\n\
         1:02:011 heure, 2 minutes et 1 secondeÀ demain\n\
         1:02:091 hour, 2 minutes, 9 secondsBye\n",
    );

    let texts: Vec<_> = entries(&transcript)
        .into_iter()
        .map(|(start, _, text)| (start, text))
        .collect();
    assert_eq!(
        texts,
        [
            (0.0, "Yo tout le monde, bienvenue sur ce nouveau vlog."),
            (1.0, "si tu veux"),
            (7.0, "N'hésitez pas à liker"),
            (60.0, "24 heures avec la boiserie"),
            (65.0, "On va se régaler"),
            (730.0, "10 trucs"),
            (3721.0, "À demain"),
            (3729.0, "Bye"),
        ]
    );
    assert_eq!(ignored(&transcript), []);

    // Said by someone: only the exact time, stuck to the figures, is left out.
    let spoken = scene.import("0:05 5 secondes plus tard\n0:09\n9 secondes de pause\n");
    assert_eq!(
        entries(&spoken),
        [
            (5.0, Some(9.0), "5 secondes plus tard"),
            (9.0, None, "9 secondes de pause"),
        ]
    );
}

#[tokio::test]
async fn the_lines_of_a_pasted_text_that_are_not_understood_are_listed_with_their_position() {
    let scene = Scene::new().await;

    let transcript = scene.import(
        "Transcription\n\n0:01 Un\n0:75 Deux\nsuite de deux\n1:5\nTrois\n0:09 Quatre\n0:12\n",
    );

    assert_eq!(
        entries(&transcript),
        [(1.0, Some(9.0), "Un"), (9.0, Some(12.0), "Quatre")]
    );
    assert_eq!(
        ignored(&transcript),
        [
            (1, "Transcription"),
            (4, "0:75 Deux"),
            (5, "suite de deux"),
            (6, "1:5"),
            (7, "Trois"),
        ]
    );
}

#[tokio::test]
async fn a_transcript_can_be_replaced_or_removed() {
    let scene = Scene::new().await;
    let first = scene.import("0:01 Un");

    // Nothing is understood: the previous transcript stays.
    let line = |line, text: &str| IgnoredLine {
        line,
        text: text.to_owned(),
    };
    assert_eq!(
        scene.engine.import_transcript(&scene.id, "Un\n\nDeux\n"),
        Err(ProjectError::NoTranscriptEntry {
            ignored: vec![line(1, "Un"), line(3, "Deux")]
        })
    );
    let project = scene.engine.last_project().unwrap().unwrap();
    assert_eq!(project.transcript, Some(first.clone()));

    let second = scene.import("0:01 Deux");
    assert_eq!(entries(&second), [(1.0, None, "Deux")]);
    assert_ne!(second.id, first.id);

    let project = scene.engine.remove_transcript(&scene.id).unwrap();
    assert_eq!(project.transcript, None);
    assert_eq!(scene.engine.last_project(), Ok(Some(project)));
}

#[tokio::test]
async fn a_transcript_file_is_read_whatever_its_encoding() {
    let scene = Scene::new().await;
    let read = |bytes: &[u8]| {
        let path = scene.dir.path().join("L'été.srt");
        std::fs::write(&path, bytes).unwrap();
        scene.engine.read_transcript_file(&path)
    };
    let expected = Ok("L’été, ça".to_owned());

    assert_eq!(read("L’été, ça".as_bytes()), expected);
    assert_eq!(read("\u{feff}L’été, ça".as_bytes()), expected);
    assert_eq!(read(b"L\x92\xe9t\xe9, \xe7a"), expected);
    let utf_16: Vec<u8> = "\u{feff}L’été, ça"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(read(&utf_16), expected);

    // A video, for instance.
    let unreadable = Err(ProjectError::UnreadableTranscriptFile);
    assert_eq!(read(b"\0\0\0\x20ftypisom"), unreadable);
    let missing = scene.dir.path().join("absent.srt");
    assert_eq!(scene.engine.read_transcript_file(&missing), unreadable);
}
