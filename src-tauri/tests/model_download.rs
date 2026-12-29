//! Tests du téléchargement du modèle Whisper, écrits à travers la façade du moteur.
//! Le modèle vient d'un serveur lancé par chaque test : rien ne passe par Internet.

mod common;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use clippy_lib::engine::{
    Dependency, Engine, ImportProgress, Problem, ProjectError, SearchPaths, Status,
};
use common::server::{send, serve};
use common::write_model;
use tempfile::TempDir;

const MULTILINGUAL: i32 = 51865;

/// Without the model of the project, which would be found first.
fn open(data_dir: &Path, address: &str) -> Engine {
    let search = SearchPaths {
        default_whisper_model: None,
        ..SearchPaths::system()
    };
    Engine::open(data_dir, search).with_model_address(address)
}

fn serve_file(bytes: Vec<u8>) -> String {
    serve(move |_, stream| {
        let head = format!("200 OK\r\nContent-Length: {}", bytes.len());
        send(stream, &head, &bytes);
    })
}

fn model(dir: &Path, vocabulary: i32) -> Vec<u8> {
    std::fs::read(write_model(dir, vocabulary)).unwrap()
}

async fn model_status(engine: &Engine) -> Status {
    let checks = engine.diagnose().await.checks;
    let mut checks = checks.into_iter();
    let check = checks.find(|check| check.dependency == Dependency::WhisperModel);
    check.unwrap().status
}

fn path_of(status: Status) -> PathBuf {
    match status {
        Status::Available { path, .. } => path.unwrap(),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn the_downloaded_model_is_used_at_once_and_at_the_next_launch() {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let bytes = model(dir.path(), MULTILINGUAL);
    let size = bytes.len() as u64;
    let address = serve_file(bytes.clone());
    let engine = open(&data, &address);
    let missing = Status::Unavailable {
        problem: Problem::NotChosen,
    };
    assert_eq!(model_status(&engine).await, missing);
    let progress = Mutex::new(Vec::new());

    let downloaded = engine
        .download_whisper_model(|step| progress.lock().unwrap().push(step))
        .await;

    assert_eq!(downloaded, Ok(()));
    let path = path_of(model_status(&engine).await);
    assert!(path.starts_with(&data), "{path:?}");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(path_of(model_status(&open(&data, &address)).await), path);
    let progress = progress.into_inner().unwrap();
    let downloading = |received| ImportProgress::Downloading {
        received,
        total: Some(size),
    };
    assert_eq!(progress.first(), Some(&downloading(0)));
    assert_eq!(progress.last(), Some(&downloading(size)));
}

#[tokio::test]
async fn a_download_that_gives_no_usable_model_changes_nothing() {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let whole = model(dir.path(), MULTILINGUAL);
    let size = whole.len();
    let refused = serve(|_, stream| send(stream, "503 Service Unavailable", b""));
    let interrupted = serve(move |_, stream| {
        let head = format!("200 OK\r\nContent-Length: {size}");
        send(stream, &head, &whole[..size / 2]);
    });
    let truncated = model(dir.path(), MULTILINGUAL)[..size - 1].to_vec();
    // The page of a hotel network, for instance.
    let page = b"<html>Connectez-vous</html>".to_vec();

    for (address, expected) in [
        (refused, "DownloadRefused { status: 503 }"),
        (interrupted, "DownloadFailed"),
        (serve_file(truncated), "InvalidModel"),
        (serve_file(page), "InvalidModel"),
        (serve_file(Vec::new()), "InvalidModel"),
        (serve_file(model(dir.path(), 51864)), "InvalidModel"),
    ] {
        let engine = open(&data, &address);
        let chosen = dir.path().join("absent.bin");
        engine.set_whisper_model_path(Some(chosen.clone())).unwrap();

        let error = engine.download_whisper_model(|_| ()).await.unwrap_err();

        assert!(format!("{error:?}").starts_with(expected), "{error:?}");
        assert_eq!(files(&data), ["settings.json"]);
        let settings = engine.diagnose().await.settings;
        assert_eq!(settings.whisper_model_path, Some(chosen));
    }
}

#[tokio::test]
async fn a_cancelled_download_leaves_nothing_and_can_be_started_again() {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let bytes = model(dir.path(), MULTILINGUAL);
    let size = bytes.len();
    let requests = AtomicUsize::new(0);
    // The first answer never ends.
    let address = serve(move |_, stream| {
        let head = format!("200 OK\r\nContent-Length: {size}");
        if requests.fetch_add(1, Ordering::SeqCst) == 0 {
            send(stream, &head, &bytes[..size / 2]);
            let _ = stream.read(&mut [0]);
        } else {
            send(stream, &head, &bytes);
        }
    });
    let engine = open(&data, &address);
    // Without a download, there is nothing to cancel.
    engine.cancel_model_download();

    let cancelled = engine.download_whisper_model(|_| engine.cancel_model_download());
    let cancelled = tokio::time::timeout(Duration::from_secs(10), cancelled).await;

    assert_eq!(cancelled, Ok(Err(ProjectError::ImportCancelled)));
    assert_eq!(files(&data), Vec::<String>::new());
    assert_eq!(engine.download_whisper_model(|_| ()).await, Ok(()));
    path_of(model_status(&engine).await);
}

#[tokio::test]
async fn a_model_already_downloaded_is_chosen_again_without_a_download() {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let engine = open(&data, &serve_file(model(dir.path(), MULTILINGUAL)));
    engine.download_whisper_model(|_| ()).await.unwrap();
    let path = path_of(model_status(&engine).await);
    engine.set_whisper_model_path(None).unwrap();
    let offline = open(&data, &serve(|_, stream| send(stream, "500 Error", b"")));

    assert_eq!(offline.download_whisper_model(|_| ()).await, Ok(()));
    assert_eq!(path_of(model_status(&offline).await), path);

    // A damaged one is downloaded again.
    std::fs::write(&path, "abîmé").unwrap();
    assert_eq!(engine.download_whisper_model(|_| ()).await, Ok(()));
    assert_eq!(path_of(model_status(&engine).await), path);
}

/// The names of the files under a directory, which may not exist.
fn files(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .flat_map(|entry| match entry.path() {
            path if path.is_dir() => files(&path),
            _ => vec![entry.file_name().into_string().unwrap()],
        })
        .collect()
}

/// Run on demand, with Internet: downloads the real model, of 574 MB.
/// `cargo test --test model_download -- --ignored`.
#[tokio::test]
#[ignore = "downloads the real model"]
async fn the_real_model_is_downloaded() {
    let dir = TempDir::new().unwrap();
    let search = SearchPaths {
        default_whisper_model: None,
        ..SearchPaths::system()
    };
    let engine = Engine::open(dir.path(), search);

    assert_eq!(engine.download_whisper_model(|_| ()).await, Ok(()));

    let path = path_of(model_status(&engine).await);
    assert_eq!(std::fs::metadata(path).unwrap().len(), 574_041_195);
}
