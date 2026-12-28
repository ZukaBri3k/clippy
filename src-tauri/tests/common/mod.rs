//! Ce que partagent les tests qui travaillent sur un projet.

use std::path::{Path, PathBuf};
use std::process::Command;

use clippy_lib::engine::{Engine, SearchPaths};

pub fn open_engine(data_dir: &Path) -> Engine {
    Engine::open(data_dir, SearchPaths::system())
}

/// Runs the reference FFmpeg, and fails with an explicit message when it is absent.
/// `arguments` is split on spaces; the output file is added at the end.
pub fn generate(arguments: &str, output: PathBuf) -> PathBuf {
    let search = SearchPaths::system();
    let ffmpeg = search
        .known_dirs
        .iter()
        .chain(&search.path_dirs)
        .map(|dir| dir.join("ffmpeg"))
        .find(|path| path.exists())
        .expect("Ce test demande FFmpeg (brew install ffmpeg-full)");
    let result = Command::new(ffmpeg)
        .args(["-v", "error", "-y"])
        .args(arguments.split_whitespace())
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "FFmpeg n'a pas pu générer la vidéo de test : {}",
        String::from_utf8_lossy(&result.stderr)
    );
    output
}

/// Two seconds of 320 × 240 video at 25 frames per second, with sound.
pub fn generate_video(output: PathBuf) -> PathBuf {
    generate(
        "-f lavfi -i testsrc2=s=320x240:r=25:d=2 -f lavfi -i sine=d=2 \
         -c:v libx264 -pix_fmt yuv420p -c:a aac",
        output,
    )
}

/// A project on a video of exactly two seconds.
pub async fn create_project(engine: &Engine, dir: &Path) -> String {
    let video = generate_video(dir.join("video.mp4"));
    let project = engine.create_project(&video).await.unwrap();
    assert_eq!(project.source.duration, 2.0);
    project.id
}
