//! Ce que partagent les tests qui travaillent sur un projet.

use std::path::{Path, PathBuf};
use std::process::Command;

use clippy_lib::engine::{
    ClipDraft, Engine, Export, GenerationError, JobState, Project, SearchPaths,
};
use tempfile::TempDir;

pub fn open_engine(data_dir: &Path) -> Engine {
    Engine::open(data_dir, SearchPaths::system())
}

/// Finds `ffmpeg` or `ffprobe`, and fails with an explicit message when it is absent.
pub fn find_tool(name: &str) -> PathBuf {
    let search = SearchPaths::system();
    search
        .known_dirs
        .iter()
        .chain(&search.path_dirs)
        .map(|dir| dir.join(name))
        .find(|path| path.exists())
        .expect("Ce test demande FFmpeg (brew install ffmpeg-full)")
}

/// Runs the reference FFmpeg. `arguments` is split on spaces; the output file is added at
/// the end.
pub fn generate(arguments: &str, output: PathBuf) -> PathBuf {
    let result = Command::new(find_tool("ffmpeg"))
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
#[allow(dead_code)] // Not every test file uses it.
pub async fn create_project(engine: &Engine, dir: &Path) -> String {
    let video = generate_video(dir.join("video.mp4"));
    let project = engine.create_project(&video).await.unwrap();
    assert_eq!(project.source.duration, 2.0);
    project.id
}

#[allow(dead_code)]
pub fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// A project whose exports go to a new folder, with one clip.
#[allow(dead_code)]
pub struct Scene {
    pub engine: Engine,
    pub project: Project,
    pub exports: PathBuf,
    pub _dir: TempDir,
}

#[allow(dead_code)]
impl Scene {
    /// `video` generates the source at the given path.
    pub async fn new(video: impl FnOnce(PathBuf) -> PathBuf, start: f64, end: f64) -> Self {
        let dir = TempDir::new().unwrap();
        let engine = open_engine(&dir.path().join("data"));
        let video = video(dir.path().join("video.mp4"));
        let exports = dir.path().join("exports");
        std::fs::create_dir(&exports).unwrap();
        let project = engine.create_project(&video).await.unwrap();
        engine.set_destination(&project.id, &exports).unwrap();
        let project = engine
            .add_clip(&project.id, draft("Le but", start, end))
            .unwrap();
        Self {
            engine,
            project,
            exports,
            _dir: dir,
        }
    }

    /// Generates the clip at this position of the list.
    pub async fn generate(&self, index: usize) -> Result<Export, GenerationError> {
        generate_clip(&self.engine, &self.project, index).await
    }
}

/// Generates one clip and returns what became of it, launch included.
#[allow(dead_code)]
pub async fn generate_clip(
    engine: &Engine,
    project: &Project,
    index: usize,
) -> Result<Export, GenerationError> {
    let id = &project.clips[index].id;
    engine
        .generate_clips(&project.id, std::slice::from_ref(id))
        .await?;
    let jobs = engine.jobs();
    let job = jobs.borrow().iter().find(|job| job.clip.id == *id).cloned();
    match job.unwrap().state {
        JobState::Finished { export } => Ok(export),
        JobState::Failed { error, .. } => Err(error),
        state => panic!("{state:?}"),
    }
}

#[allow(dead_code)]
pub fn draft(title: &str, start: f64, end: f64) -> ClipDraft {
    ClipDraft {
        title: title.to_owned(),
        start,
        end,
    }
}
