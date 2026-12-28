//! Tests de l'import d'une vidéo depuis une adresse, écrits à travers la façade du moteur.
//! Les fichiers viennent d'un serveur lancé par chaque test : rien ne passe par Internet.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use clippy_lib::engine::{Engine, ImportProgress, Project, ProjectError, SearchPaths};
use common::{create_project, generate, generate_video, open_engine};
use tempfile::TempDir;

/// Serves every request with `respond`, which receives the request without its body, and returns the
/// address of the server.
fn serve(respond: impl Fn(&str, &mut TcpStream) + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let head: Vec<String> = lines
                .by_ref()
                .map_while(Result::ok)
                .take_while(|line| !line.is_empty())
                .collect();
            if !head.is_empty() {
                respond(&head.join("\n"), &mut stream);
            }
        }
    });
    address
}

fn path_of(request: &str) -> &str {
    request.split(' ').nth(1).unwrap()
}

/// The client may have left before the end: that is not a failure of the server.
fn send(stream: &mut TcpStream, head: &str, body: &[u8]) {
    let _ = write!(stream, "HTTP/1.1 {head}\r\nConnection: close\r\n\r\n");
    let _ = stream.write_all(body);
}

fn send_video(stream: &mut TcpStream, video: &[u8]) {
    let head = format!(
        "200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}",
        video.len()
    );
    send(stream, &head, video);
}

/// Every file under a directory, which may not exist.
fn files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .map(|entry| entry.unwrap().path())
        .flat_map(|path| {
            if path.is_dir() {
                files(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

#[tokio::test]
async fn a_video_is_downloaded_into_the_application_data_with_its_progress() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let video = std::fs::read(generate_video(dir.path().join("video.mp4"))).unwrap();
    let size = video.len() as u64;
    let served = video.clone();
    let address = serve(move |_, stream| send_video(stream, &served));
    let engine = open_engine(&app_data);
    let progress = Mutex::new(Vec::new());

    let project = engine
        .create_project_from_url(
            &format!("{address}/campagne/L%27%C3%A9t%C3%A9.mp4?jeton=a%2Fb"),
            |step| progress.lock().unwrap().push(step),
        )
        .await
        .unwrap();

    let path = &project.source.path;
    assert!(path.starts_with(&app_data), "{path:?}");
    assert_eq!(path.file_name().unwrap(), "L'été.mp4");
    assert_eq!(std::fs::read(path).unwrap(), video);
    assert_eq!(project.source.duration, 2.0);
    assert_eq!(engine.last_project(), Ok(Some(project)));

    let progress = progress.into_inner().unwrap();
    let downloading = |received| ImportProgress::Downloading {
        received,
        total: Some(size),
    };
    assert_eq!(progress.first(), Some(&downloading(0)));
    assert_eq!(
        progress[progress.len() - 2..],
        [downloading(size), ImportProgress::Analysing]
    );
}

#[tokio::test]
async fn an_address_is_checked_before_the_dependencies() {
    let dir = TempDir::new().unwrap();
    let engine = Engine::open(dir.path(), SearchPaths::default());

    for (address, error) in [
        ("https://youtu.be/dQw4w9WgXcQ", ProjectError::YoutubeLink),
        ("ma vidéo", ProjectError::InvalidUrl),
        ("https://video.invalid/v.mp4", ProjectError::FfprobeNotFound),
    ] {
        let result = engine.create_project_from_url(address, ignore).await;
        assert_eq!(result, Err(error), "{address}");
    }
}

/// The address a redirection comes from can hold a private access token.
#[tokio::test]
async fn the_address_is_not_given_to_the_server_it_redirects_to() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(dir.path());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let received = requests.clone();
    let address = serve(move |request, stream| {
        received.lock().unwrap().push(request.to_owned());
        if path_of(request) == "/first?token=secret" {
            send(stream, "302 Found\r\nLocation: /second", b"");
        } else {
            send(stream, "404 Not Found", b"");
        }
    });

    let result = engine
        .create_project_from_url(&format!("{address}/first?token=secret"), ignore)
        .await;

    assert_eq!(result, Err(ProjectError::DownloadRefused { status: 404 }));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(!requests[1].contains("secret"), "{}", requests[1]);
}

/// Serves the beginning of a file, then nothing more until the client leaves.
fn serve_stalled() -> String {
    serve(|_, stream| {
        let head = "200 OK\r\nContent-Type: video/mp4\r\nContent-Length: 1000000";
        send(stream, head, &[0; 1000]);
        // Later than the interval between two reports of the progress.
        std::thread::sleep(Duration::from_millis(200));
        let _ = stream.write_all(&[0; 1000]);
        let _ = stream.read(&mut [0]);
    })
}

const HAS_STARTED: fn(ImportProgress) -> bool =
    |step| matches!(step, ImportProgress::Downloading { received, .. } if received > 0);

fn ignore(_: ImportProgress) {}

#[tokio::test]
async fn an_address_that_does_not_give_a_video_is_refused_without_leaving_a_file() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let video = generate(
        "-f lavfi -i testsrc2=s=320x240:r=25:d=4 -c:v libx264 -pix_fmt yuv420p \
         -movflags +faststart",
        dir.path().join("video.mp4"),
    );
    let video = std::fs::read(video).unwrap();
    let sound = generate("-f lavfi -i sine=d=1 -c:a aac", dir.path().join("a.mp4"));
    let sound = std::fs::read(sound).unwrap();
    let address = serve(move |request, stream| match path_of(request) {
        "/page.mp4" => send(
            stream,
            "200 OK\r\nContent-Type: text/html; charset=utf-8",
            b"<!doctype html>",
        ),
        "/playlist" => send(
            stream,
            "200 OK\r\nContent-Type: application/vnd.apple.mpegURL",
            b"#EXTM3U",
        ),
        "/text.mp4" => send_video(stream, b"Ceci n'est pas une video."),
        "/sound.mp4" => send_video(stream, &sound),
        "/half.mp4" => send_video(stream, &video[..video.len() / 2]),
        "/interrupted.mp4" => {
            let head = format!("200 OK\r\nContent-Length: {}", video.len());
            send(stream, &head, &video[..video.len() / 2]);
        }
        "/unprotected.mp4" => send(
            stream,
            "302 Found\r\nLocation: http://video.invalid/v.mp4",
            b"",
        ),
        "/private.mp4" => send(stream, "403 Forbidden\r\nContent-Type: text/html", b""),
        _ => send(stream, "404 Not Found\r\nContent-Type: text/html", b""),
    });

    for (address, error) in [
        ("".to_owned(), ProjectError::InvalidUrl),
        ("ma vidéo".to_owned(), ProjectError::InvalidUrl),
        ("/Users/moi/video.mp4".to_owned(), ProjectError::InvalidUrl),
        ("file:///etc/hosts".to_owned(), ProjectError::InvalidUrl),
        (
            "ftp://video.invalid/v.mp4".to_owned(),
            ProjectError::InvalidUrl,
        ),
        (
            "http://video.invalid/v.mp4".to_owned(),
            ProjectError::InvalidUrl,
        ),
        (format!("{address}/page.mp4"), ProjectError::NotAVideoUrl),
        (format!("{address}/playlist"), ProjectError::NotAVideoUrl),
        (format!("{address}/text.mp4"), ProjectError::UnreadableVideo),
        (format!("{address}/sound.mp4"), ProjectError::NoVideoTrack),
        (format!("{address}/half.mp4"), ProjectError::IncompleteVideo),
        (
            format!("{address}/private.mp4"),
            ProjectError::DownloadRefused { status: 403 },
        ),
        (
            format!("{address}/absent.mp4"),
            ProjectError::DownloadRefused { status: 404 },
        ),
        (
            format!("{address}/unprotected.mp4"),
            ProjectError::UnprotectedRedirect,
        ),
    ] {
        let result = engine.create_project_from_url(&address, ignore).await;
        assert_eq!(result, Err(error), "{address}");
        assert_eq!(files(&app_data), [] as [PathBuf; 0], "{address}");
    }
    for address in [
        format!("{address}/interrupted.mp4"),
        "https://127.0.0.1:1/v.mp4".into(),
    ] {
        let result = engine.create_project_from_url(&address, ignore).await;
        assert!(
            matches!(result, Err(ProjectError::DownloadFailed { .. })),
            "{address}: {result:?}"
        );
        assert_eq!(files(&app_data), [] as [PathBuf; 0], "{address}");
    }
}

#[tokio::test]
async fn a_cancelled_import_leaves_no_file_and_no_project() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let video = std::fs::read(generate_video(dir.path().join("video.mp4"))).unwrap();
    let complete = serve(move |_, stream| send_video(stream, &video));
    let is_analysing = |step| step == ImportProgress::Analysing;

    // Without an import, there is nothing to cancel.
    engine.cancel_import();
    for (address, cancel_when) in [
        (
            serve_stalled(),
            &HAS_STARTED as &dyn Fn(ImportProgress) -> bool,
        ),
        (complete.clone(), &is_analysing),
    ] {
        let import = engine.create_project_from_url(&address, |step| {
            if cancel_when(step) {
                assert_ne!(files(&app_data), [] as [PathBuf; 0]);
                engine.cancel_import();
            }
        });
        let result = tokio::time::timeout(Duration::from_secs(10), import).await;
        assert_eq!(result, Ok(Err(ProjectError::ImportCancelled)));
        assert_eq!(files(&app_data), [] as [PathBuf; 0]);
        assert_eq!(engine.last_project(), Ok(None));
    }

    // The cancellation does not affect the next import.
    assert!(
        engine
            .create_project_from_url(&complete, ignore)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn an_import_replaces_the_one_in_progress() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let video = std::fs::read(generate_video(dir.path().join("video.mp4"))).unwrap();
    let complete = serve(move |_, stream| send_video(stream, &video));
    let stalled = serve_stalled();

    let (first, second) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(
            engine.create_project_from_url(&stalled, ignore),
            engine.create_project_from_url(&complete, ignore),
        )
    })
    .await
    .unwrap();

    assert_eq!(first, Err(ProjectError::ImportCancelled));
    assert_eq!(engine.last_project(), Ok(Some(second.unwrap())));
}

#[tokio::test]
async fn a_download_interrupted_by_the_end_of_the_application_is_deleted_at_the_next_launch() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let video = std::fs::read(generate_video(dir.path().join("video.mp4"))).unwrap();
    let complete = serve(move |_, stream| send_video(stream, &video));
    let stalled = serve_stalled();
    let engine = open_engine(&app_data);
    let project = engine
        .create_project_from_url(&complete, ignore)
        .await
        .unwrap();
    let before = files(&app_data);

    let mut import = Box::pin(engine.create_project_from_url(&stalled, ignore));
    let unfinished = tokio::time::timeout(Duration::from_secs(1), &mut import).await;
    assert!(unfinished.is_err());
    assert_eq!(files(&app_data).len(), before.len() + 1);
    // Like the end of the process, this runs none of the code that cleans up.
    std::mem::forget(import);
    let engine = open_engine(&app_data);

    assert_eq!(files(&app_data), before);
    assert_eq!(engine.last_project(), Ok(Some(project)));
}

#[tokio::test]
async fn a_youtube_link_is_never_downloaded_and_becomes_the_reference_of_a_project() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let link = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

    for link in [
        link,
        "  https://youtu.be/dQw4w9WgXcQ?t=12\n",
        "http://m.youtube.com/shorts/dQw4w9WgXcQ",
        "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
        "youtube.com/watch?v=dQw4w9WgXcQ",
    ] {
        assert_eq!(
            engine.create_project_from_url(link, ignore).await,
            Err(ProjectError::YoutubeLink),
            "{link}"
        );
    }
    assert_eq!(files(&app_data), [] as [PathBuf; 0]);

    let id = create_project(&engine, dir.path()).await;
    let with_reference: Project = engine.set_reference(&id, link).unwrap();
    assert_eq!(with_reference.reference.as_deref(), Some(link));
    for other in [
        "",
        "https://youtube.com.video.invalid/v",
        "https://notyoutube.com/v",
    ] {
        assert_eq!(
            engine.set_reference(&id, other),
            Err(ProjectError::NotAYoutubeLink),
            "{other}"
        );
    }
    assert_eq!(
        open_engine(&app_data).last_project(),
        Ok(Some(with_reference))
    );

    // Without a scheme, the link is completed so that it can be opened.
    let completed = engine.set_reference(&id, " youtu.be/dQw4w9WgXcQ ").unwrap();
    assert_eq!(
        completed.reference.as_deref(),
        Some("https://youtu.be/dQw4w9WgXcQ")
    );
}
