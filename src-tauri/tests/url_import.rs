//! Tests de l'import d'une vidéo depuis une adresse, écrits à travers la façade du moteur.
//! Les fichiers viennent d'un serveur lancé par chaque test : rien ne passe par Internet.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use clippy_lib::engine::{Engine, ImportProgress, ProjectError, SearchPaths};
use common::{find_tool, generate, generate_video, open_engine};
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
async fn a_downloaded_video_is_deleted_with_the_last_project_that_uses_it() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let video = std::fs::read(generate_video(dir.path().join("video.mp4"))).unwrap();
    let address = serve(move |_, stream| send_video(stream, &video));
    let engine = open_engine(&app_data);
    let first = engine
        .create_project_from_url(&format!("{address}/v.mp4"), ignore)
        .await
        .unwrap();
    let path = &first.source.path;
    let second = engine.create_project(path).await.unwrap();
    let list = engine.projects().unwrap().projects;
    assert!(list.iter().all(|project| project.downloaded));

    engine.delete_project(&first.id).unwrap();
    assert!(path.exists());

    engine.delete_project(&second.id).unwrap();
    assert_eq!(files(&app_data), Vec::<PathBuf>::new());
}

#[tokio::test]
async fn an_address_is_checked_before_the_dependencies() {
    let dir = TempDir::new().unwrap();
    let engine = Engine::open(dir.path(), SearchPaths::default());

    for (address, error) in [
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

    let started = tokio::sync::Notify::new();
    let mut import = Box::pin(engine.create_project_from_url(&stalled, |step| {
        if HAS_STARTED(step) {
            started.notify_one();
        }
    }));
    tokio::select! {
        finished = &mut import => panic!("{finished:?}"),
        () = started.notified() => {}
    }
    assert_eq!(files(&app_data).len(), before.len() + 1);
    // Like the end of the process, this runs none of the code that cleans up.
    std::mem::forget(import);
    let engine = open_engine(&app_data);

    assert_eq!(files(&app_data), before);
    assert_eq!(engine.last_project(), Ok(Some(project)));
}

/// Installs a program that answers like yt-dlp: `download` is what it does, in the
/// directory that receives the video. The tests never contact YouTube.
fn install_yt_dlp(dir: &Path, download: &str) -> SearchPaths {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 2026.12.12; exit; fi\n\
         for link; do :; done\n{download}\n"
    );
    std::fs::write(bin.join("yt-dlp"), script).unwrap();
    let executable = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(bin.join("yt-dlp"), executable).unwrap();
    let mut search = SearchPaths::system();
    search.known_dirs.insert(0, bin);
    search
}

const YOUTUBE_LINK: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

#[tokio::test]
async fn a_youtube_video_is_downloaded_and_its_link_kept_as_the_reference() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let video = generate_video(dir.path().join("video.mp4"));
    // YouTube gives the image, then the sound: 800 + 200 bytes.
    let search = install_yt_dlp(
        dir.path(),
        &format!(
            "[ \"$link\" = '{YOUTUBE_LINK}' ] || exit 1\n\
             echo 'clippy-total 1000'\n\
             echo 'clippy-progress 0'; echo 'clippy-progress 800'; sleep 0.2\n\
             echo 'clippy-progress 100'; echo 'clippy-progress 200'\n\
             cp '{}' \"L'été.mp4\"",
            video.display()
        ),
    );

    for link in [
        YOUTUBE_LINK,
        "  https://youtu.be/dQw4w9WgXcQ?t=12\n",
        "http://m.youtube.com/shorts/dQw4w9WgXcQ",
        "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
        "youtube.com/watch?list=PL123&v=dQw4w9WgXcQ",
    ] {
        let engine = Engine::open(&app_data, search.clone());
        let progress = Mutex::new(Vec::new());
        let project = engine
            .create_project_from_url(link, |step| progress.lock().unwrap().push(step))
            .await
            .unwrap_or_else(|error| panic!("{link}: {error:?}"));

        let path = &project.source.path;
        assert!(path.starts_with(&app_data), "{path:?}");
        assert_eq!(path.file_name().unwrap(), "L'été.mp4");
        assert_eq!(project.reference.as_deref(), Some(YOUTUBE_LINK));
        assert_eq!(open_engine(&app_data).last_project(), Ok(Some(project)));

        let received: Vec<u64> = progress
            .into_inner()
            .unwrap()
            .into_iter()
            .filter_map(|step| match step {
                ImportProgress::Downloading { received, .. } => Some(received),
                ImportProgress::Analysing => None,
            })
            .collect();
        assert!(received.is_sorted(), "{received:?}");
        assert_eq!(received.last(), Some(&1000));
    }
}

#[tokio::test]
async fn a_youtube_video_that_cannot_be_downloaded_is_explained_and_leaves_no_file() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let private = "ERROR: [youtube] dQw4w9WgXcQ: Private video";
    let refused =
        format!("echo part > v.mp4.part; echo 'WARNING: old' >&2; echo '{private}' >&2; exit 1");
    let refusal = ProjectError::YoutubeRefused {
        reason: "[youtube] dQw4w9WgXcQ: Private video".to_owned(),
    };

    for (download, link, error) in [
        (refused.as_str(), YOUTUBE_LINK, refusal),
        // yt-dlp ignores a live broadcast without calling it an error.
        ("exit 0", YOUTUBE_LINK, ProjectError::LiveVideo),
        (
            "exit 0",
            "https://www.youtube.com/@chaine",
            ProjectError::NotAYoutubeVideo,
        ),
        (
            "exit 0",
            "https://www.youtube.com/playlist?list=PL123",
            ProjectError::NotAYoutubeVideo,
        ),
        (
            "exit 0",
            "https://youtu.be/--exec",
            ProjectError::NotAYoutubeVideo,
        ),
    ] {
        let engine = Engine::open(&app_data, install_yt_dlp(dir.path(), download));
        let result = engine.create_project_from_url(link, ignore).await;
        assert_eq!(result, Err(error), "{link}");
        assert_eq!(files(&app_data), [] as [PathBuf; 0], "{link}");
    }
}

#[tokio::test]
async fn without_yt_dlp_only_youtube_is_unavailable() {
    let dir = TempDir::new().unwrap();
    let video = std::fs::read(generate_video(dir.path().join("video.mp4"))).unwrap();
    let address = serve(move |_, stream| send_video(stream, &video));
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    for name in ["ffmpeg", "ffprobe"] {
        std::os::unix::fs::symlink(find_tool(name), bin.join(name)).unwrap();
    }
    let search = SearchPaths {
        known_dirs: vec![bin],
        ..SearchPaths::default()
    };
    let engine = Engine::open(dir.path().join("data"), search);

    let from_youtube = engine.create_project_from_url(YOUTUBE_LINK, ignore).await;
    let from_file = engine.create_project_from_url(&address, ignore).await;

    assert_eq!(from_youtube, Err(ProjectError::YtDlpNotFound));
    assert_eq!(from_file.unwrap().reference, None);
}

#[tokio::test]
async fn cancelling_a_youtube_download_stops_everything_it_has_started() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let survivor = dir.path().join("survivor");
    let search = install_yt_dlp(
        dir.path(),
        &format!(
            "echo part > v.mp4.part; (sleep 1; echo alive > '{}') &\n\
             sleep 0.2; echo 'clippy-progress 10'; wait",
            survivor.display()
        ),
    );
    let engine = Engine::open(&app_data, search);

    let import = engine.create_project_from_url(YOUTUBE_LINK, |step| {
        if HAS_STARTED(step) {
            engine.cancel_import();
        }
    });
    let result = tokio::time::timeout(Duration::from_secs(10), import).await;

    assert_eq!(result, Ok(Err(ProjectError::ImportCancelled)));
    assert_eq!(files(&app_data), [] as [PathBuf; 0]);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!survivor.exists());
}

/// Run on demand, with the real yt-dlp and Internet:
/// `cargo test --test url_import -- --ignored`.
#[tokio::test]
#[ignore = "contacts YouTube"]
async fn the_real_yt_dlp_downloads_a_video() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(dir.path());

    // « Me at the zoo », nineteen seconds long.
    let link = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
    let steps = Mutex::new(Vec::new());
    let project = engine
        .create_project_from_url(link, |step| steps.lock().unwrap().push(step))
        .await
        .unwrap();

    println!("{project:?}\n{:?}", steps.lock().unwrap());
    assert!((project.source.duration - 19.0).abs() < 1.0);
    assert!(project.source.has_audio);
}
