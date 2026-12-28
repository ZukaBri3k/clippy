//! Tests du diagnostic, tous écrits à travers la façade du moteur.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use clippy_lib::engine::{
    Capabilities, Dependency, Diagnostic, Engine, Impact, Problem, SearchPaths, Status,
};
use tempfile::TempDir;

/// The reference FFmpeg installation. Tests that need it fail loudly when it is absent.
/// The Whisper model of the project is left out: it is not versioned.
fn system_search() -> SearchPaths {
    SearchPaths {
        default_whisper_model: None,
        ..SearchPaths::system()
    }
}

fn status(diagnostic: &Diagnostic, dependency: Dependency) -> &Status {
    &diagnostic
        .checks
        .iter()
        .find(|check| check.dependency == dependency)
        .unwrap_or_else(|| panic!("{dependency:?} is not part of the diagnostic"))
        .status
}

fn problem(diagnostic: &Diagnostic, dependency: Dependency) -> &Problem {
    match status(diagnostic, dependency) {
        Status::Unavailable { problem } => problem,
        available => panic!("{dependency:?} should be unavailable: {available:?}"),
    }
}

fn ffmpeg_path(diagnostic: &Diagnostic) -> &Path {
    match status(diagnostic, Dependency::Ffmpeg) {
        Status::Available {
            path: Some(path), ..
        } => path,
        other => panic!("FFmpeg should be available: {other:?}"),
    }
}

/// Installs programs that answer like FFmpeg and FFprobe of the given version, with
/// `libx264` and AAC but neither the `ass` nor the `whisper` filter. They stand for
/// installations that cannot be expected on the machine running the tests.
fn install_basic_ffmpeg(dir: &Path, version: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    for name in ["ffmpeg", "ffprobe"] {
        let script = format!(
            r#"#!/bin/sh
case "$*" in
  *-version*) echo "{name} version {version} Copyright (c) the FFmpeg developers" ;;
  *-encoders*) echo " V....D libx264 H.264"; echo " A....D aac AAC" ;;
  *-filters*) echo " .. scale V->V Resize, unlike ass or whisper." ;;
esac
"#
        );
        let path = dir.join(name);
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    dir.join("ffmpeg")
}

/// Adds a line at the start of an installed program, to change how it answers.
fn prepend_to_script(program: &Path, line: &str) {
    let script = std::fs::read_to_string(program).unwrap();
    let script = script.replacen("#!/bin/sh\n", &format!("#!/bin/sh\n{line}\n"), 1);
    std::fs::write(program, script).unwrap();
}

/// Writes the smallest complete whisper.cpp model: every section of the format, with one
/// token and one tensor. It is well formed, but it cannot transcribe anything.
fn write_model(dir: &Path, vocabulary: i32) -> PathBuf {
    let mut bytes = b"lmgg".to_vec();
    let numbers = |values: &[i32]| {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    bytes.extend(numbers(&[
        vocabulary, 1500, 384, 6, 4, 448, 384, 6, 4, 80, 1,
    ]));
    bytes.extend(numbers(&[1, 2, 0, 0])); // mel filters: 1 × 2 numbers
    bytes.extend(numbers(&[1, 2])); // one token of two bytes
    bytes.extend(b"ab");
    bytes.extend(numbers(&[2, 4, 1, 3, 2])); // tensor of 3 × 2 half-precision numbers
    bytes.extend(b"name");
    bytes.extend([0; 12]);

    let path = dir.join("modèle d'essai.bin");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[tokio::test]
async fn yt_dlp_is_only_needed_for_youtube() {
    let data = TempDir::new().unwrap();
    let mut search = system_search();
    search.path_dirs.clear();
    search.known_dirs = vec![data.path().join("bin")];
    install_basic_ffmpeg(&search.known_dirs[0], "8.0");
    let engine = Engine::open(data.path().join("data"), search.clone());

    let without = engine.diagnose().await;
    let program = search.known_dirs[0].join("yt-dlp");
    std::fs::write(&program, "#!/bin/sh\necho 2026.12.12\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let with = engine.diagnose().await;

    assert_eq!(
        problem(&without, Dependency::YtDlp),
        &Problem::YtDlpNotFound
    );
    assert!(without.capabilities.generation);
    assert_eq!(
        status(&with, Dependency::YtDlp),
        &Status::Available {
            path: Some(program),
            version: Some("2026.12.12".to_owned())
        }
    );
}

/// Fails with an explicit message when the machine has no complete FFmpeg.
fn require_complete_ffmpeg(diagnostic: &Diagnostic) {
    for check in &diagnostic.checks {
        assert!(
            matches!(
                check.dependency,
                Dependency::WhisperModel | Dependency::YtDlp
            ) || matches!(check.status, Status::Available { .. }),
            "Ce test demande un FFmpeg complet (brew install ffmpeg-full) : {check:?}"
        );
    }
}

#[tokio::test]
async fn a_complete_ffmpeg_and_a_model_make_everything_available() {
    let data = TempDir::new().unwrap();
    let engine = Engine::open(data.path(), system_search());
    engine
        .set_whisper_model_path(Some(write_model(data.path(), 51866)))
        .unwrap();

    let diagnostic = engine.diagnose().await;

    require_complete_ffmpeg(&diagnostic);
    assert!(matches!(
        status(&diagnostic, Dependency::WhisperModel),
        Status::Available { .. }
    ));
    assert_eq!(
        diagnostic.capabilities,
        Capabilities {
            generation: true,
            subtitles: true,
            transcription: true
        }
    );
}

#[tokio::test]
async fn without_ffmpeg_generation_is_blocked() {
    let data = TempDir::new().unwrap();
    let engine = Engine::open(data.path(), SearchPaths::default());

    let diagnostic = engine.diagnose().await;

    assert_eq!(problem(&diagnostic, Dependency::Ffmpeg), &Problem::NotFound);
    assert_eq!(
        problem(&diagnostic, Dependency::Ffprobe),
        &Problem::NotFound
    );
    assert_eq!(
        problem(&diagnostic, Dependency::Libx264),
        &Problem::FfmpegNotFound
    );
    assert_eq!(
        diagnostic.capabilities,
        Capabilities {
            generation: false,
            subtitles: false,
            transcription: false
        }
    );
}

#[tokio::test]
async fn without_a_model_subtitles_need_a_transcript() {
    let data = TempDir::new().unwrap();
    let engine = Engine::open(data.path(), system_search());

    let not_chosen = engine.diagnose().await;
    require_complete_ffmpeg(&not_chosen);
    engine
        .set_whisper_model_path(Some(data.path().join("absent.bin")))
        .unwrap();
    let missing = engine.diagnose().await;

    assert_eq!(
        problem(&not_chosen, Dependency::WhisperModel),
        &Problem::NotChosen
    );
    assert_eq!(
        problem(&missing, Dependency::WhisperModel),
        &Problem::FileNotFound
    );
    for diagnostic in [not_chosen, missing] {
        assert_eq!(
            diagnostic.capabilities,
            Capabilities {
                generation: true,
                subtitles: true,
                transcription: false
            }
        );
    }
}

#[tokio::test]
async fn a_file_that_is_not_a_multilingual_model_is_refused() {
    let data = TempDir::new().unwrap();
    let engine = Engine::open(data.path(), SearchPaths::default());

    let other_file = data.path().join("notes.bin");
    std::fs::write(&other_file, "Ceci n'est pas un modèle.").unwrap();
    engine.set_whisper_model_path(Some(other_file)).unwrap();
    assert_eq!(
        problem(&engine.diagnose().await, Dependency::WhisperModel),
        &Problem::NotAWhisperModel
    );

    // 51864 is the vocabulary size of the `.en` models.
    let english_only = write_model(data.path(), 51864);
    engine.set_whisper_model_path(Some(english_only)).unwrap();
    assert_eq!(
        problem(&engine.diagnose().await, Dependency::WhisperModel),
        &Problem::EnglishOnlyModel
    );
}

#[tokio::test]
async fn an_ffmpeg_without_the_filters_still_exports_without_subtitles() {
    let data = TempDir::new().unwrap();
    let ffmpeg = data.path().join("basic");
    install_basic_ffmpeg(&ffmpeg, "8.0.1");
    let search = SearchPaths {
        known_dirs: vec![ffmpeg],
        ..SearchPaths::default()
    };

    let diagnostic = Engine::open(data.path(), search).diagnose().await;

    for (dependency, impact) in [
        (Dependency::AssFilter, Impact::SubtitlesUnavailable),
        // A transcript is useless as long as subtitles cannot be drawn.
        (Dependency::WhisperFilter, Impact::SubtitlesUnavailable),
    ] {
        assert_eq!(problem(&diagnostic, dependency), &Problem::NotIncluded);
        let check = diagnostic
            .checks
            .iter()
            .find(|check| check.dependency == dependency);
        assert_eq!(check.unwrap().impact, impact);
    }
    assert_eq!(
        diagnostic.capabilities,
        Capabilities {
            generation: true,
            subtitles: false,
            transcription: false
        }
    );
}

#[tokio::test]
async fn an_ffmpeg_older_than_version_8_blocks_generation() {
    let data = TempDir::new().unwrap();
    let ffmpeg = data.path().join("old");
    install_basic_ffmpeg(&ffmpeg, "7.1.2");
    let search = SearchPaths {
        known_dirs: vec![ffmpeg],
        ..SearchPaths::default()
    };

    let diagnostic = Engine::open(data.path(), search).diagnose().await;

    assert!(matches!(
        problem(&diagnostic, Dependency::Ffmpeg),
        Problem::UnsupportedVersion { version, .. } if version == "7.1.2"
    ));
    assert!(!diagnostic.capabilities.generation);
}

#[tokio::test]
async fn ffmpeg_is_searched_in_the_chosen_then_known_then_path_locations() {
    let data = TempDir::new().unwrap();
    let chosen = install_basic_ffmpeg(&data.path().join("chosen dir"), "8.1");
    let known = install_basic_ffmpeg(&data.path().join("known"), "8.2");
    let on_path = install_basic_ffmpeg(&data.path().join("path"), "8.3");
    let search = SearchPaths {
        known_dirs: vec![known.parent().unwrap().into()],
        path_dirs: vec![on_path.parent().unwrap().into()],
        ..SearchPaths::default()
    };
    let engine = Engine::open(data.path(), search);

    engine.set_ffmpeg_path(Some(chosen.clone())).unwrap();
    assert_eq!(ffmpeg_path(&engine.diagnose().await), chosen);

    engine.set_ffmpeg_path(None).unwrap();
    assert_eq!(ffmpeg_path(&engine.diagnose().await), known);

    std::fs::remove_file(&known).unwrap();
    assert_eq!(ffmpeg_path(&engine.diagnose().await), on_path);
}

#[tokio::test]
async fn an_unusable_chosen_ffmpeg_is_reported_and_replaced_by_the_search() {
    let data = TempDir::new().unwrap();
    let known = install_basic_ffmpeg(&data.path().join("known"), "8.0");
    let search = SearchPaths {
        known_dirs: vec![known.parent().unwrap().into()],
        ..SearchPaths::default()
    };
    let engine = Engine::open(data.path(), search);
    engine
        .set_ffmpeg_path(Some(data.path().join("absent")))
        .unwrap();

    let diagnostic = engine.diagnose().await;

    assert_eq!(ffmpeg_path(&diagnostic), known);
    assert!(diagnostic.chosen_ffmpeg_ignored);
}

#[tokio::test]
async fn chosen_locations_survive_a_restart() {
    let data = TempDir::new().unwrap();
    let app_data = data.path().join("not created yet");
    let ffmpeg = install_basic_ffmpeg(&data.path().join("chosen"), "8.0");
    let model = write_model(data.path(), 51865);
    let engine = Engine::open(&app_data, SearchPaths::default());
    engine.set_ffmpeg_path(Some(ffmpeg.clone())).unwrap();
    engine.set_whisper_model_path(Some(model.clone())).unwrap();
    drop(engine);

    let reopened = Engine::open(&app_data, SearchPaths::default());
    let diagnostic = reopened.diagnose().await;

    assert_eq!(ffmpeg_path(&diagnostic), ffmpeg);
    assert_eq!(diagnostic.settings.ffmpeg_path, Some(ffmpeg));
    assert_eq!(diagnostic.settings.whisper_model_path, Some(model));
    assert!(matches!(
        status(&diagnostic, Dependency::WhisperModel),
        Status::Available { .. }
    ));
}

#[tokio::test]
async fn an_interrupted_model_download_is_refused() {
    let data = TempDir::new().unwrap();
    let engine = Engine::open(data.path(), SearchPaths::default());
    let model = write_model(data.path(), 51866);
    let complete = std::fs::read(&model).unwrap();
    engine.set_whisper_model_path(Some(model.clone())).unwrap();

    for length in [8, 60, complete.len() - 1] {
        std::fs::write(&model, &complete[..length]).unwrap();
        assert_eq!(
            problem(&engine.diagnose().await, Dependency::WhisperModel),
            &Problem::IncompleteModel,
            "{length} bytes out of {}",
            complete.len()
        );
    }
}

#[tokio::test]
async fn a_development_build_is_judged_by_its_library_version() {
    // FFmpeg 7 contains libavutil 59, FFmpeg 8 contains libavutil 60.
    for (libavutil, supported) in [(59, false), (60, true)] {
        let data = TempDir::new().unwrap();
        let ffmpeg = install_basic_ffmpeg(data.path(), "N-121000-gabcdef0123");
        prepend_to_script(
            &ffmpeg,
            &format!(
                r#"case "$*" in *-version*) trap 'echo "libavutil      {libavutil}.  8.100 / {libavutil}.  8.100"' EXIT ;; esac"#
            ),
        );
        let search = SearchPaths {
            known_dirs: vec![data.path().into()],
            ..SearchPaths::default()
        };

        let diagnostic = Engine::open(data.path(), search).diagnose().await;

        assert_eq!(diagnostic.capabilities.generation, supported);
    }
}

#[tokio::test]
async fn a_capability_that_cannot_be_read_is_not_reported_as_missing() {
    let data = TempDir::new().unwrap();
    let ffmpeg = install_basic_ffmpeg(data.path(), "8.0");
    prepend_to_script(&ffmpeg, r#"case "$*" in *-encoders*) exit 1 ;; esac"#);
    let search = SearchPaths {
        known_dirs: vec![data.path().into()],
        ..SearchPaths::default()
    };

    let diagnostic = Engine::open(data.path(), search).diagnose().await;

    assert_eq!(
        problem(&diagnostic, Dependency::Libx264),
        &Problem::QueryFailed
    );
    assert!(!diagnostic.capabilities.generation);
}

#[tokio::test]
async fn the_default_model_is_used_until_the_user_chooses_another() {
    let data = TempDir::new().unwrap();
    let default_dir = data.path().join("default");
    std::fs::create_dir(&default_dir).unwrap();
    let default_model = write_model(&default_dir, 51866);
    let chosen_model = write_model(data.path(), 51865);
    let search = SearchPaths {
        default_whisper_model: Some(default_model.clone()),
        ..SearchPaths::default()
    };
    let engine = Engine::open(data.path(), search);
    let available = |path: &Path| Status::Available {
        path: Some(path.into()),
        version: None,
    };

    let diagnostic = engine.diagnose().await;
    assert_eq!(
        status(&diagnostic, Dependency::WhisperModel),
        &available(&default_model)
    );

    engine
        .set_whisper_model_path(Some(chosen_model.clone()))
        .unwrap();
    let diagnostic = engine.diagnose().await;
    assert_eq!(
        status(&diagnostic, Dependency::WhisperModel),
        &available(&chosen_model)
    );

    engine.set_whisper_model_path(None).unwrap();
    std::fs::remove_file(&default_model).unwrap();
    let diagnostic = engine.diagnose().await;
    assert_eq!(
        problem(&diagnostic, Dependency::WhisperModel),
        &Problem::NotChosen
    );
}
