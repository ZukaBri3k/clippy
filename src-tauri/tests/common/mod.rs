//! Ce que partagent les tests qui travaillent sur un projet.

// No test file uses all of it.
#![allow(dead_code)]

pub mod faces;
pub mod server;

use std::path::{Path, PathBuf};
use std::process::Command;

use clippy_lib::engine::{
    ClipDraft, Engine, Export, Framing, FramingMode, GamingSettings, GenerationError, Job,
    JobState, Project, SearchPaths,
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
pub async fn create_project(engine: &Engine, dir: &Path) -> String {
    let video = generate_video(dir.join("video.mp4"));
    let project = engine.create_project(&video).await.unwrap();
    assert_eq!(project.source.duration, 2.0);
    project.id
}

/// The names in a folder, sorted.
pub fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// A project whose exports go to a new folder, with one clip in manual framing.
pub struct Scene {
    pub engine: Engine,
    pub project: Project,
    pub exports: PathBuf,
    pub _dir: TempDir,
}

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
        let project = add_manual_clip(&engine, &project.id, draft("Le but", start, end));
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

/// Adds a clip whose framing is manual, for the tests about something else: a new clip is
/// automatic, and its faces would be searched.
pub fn add_manual_clip(engine: &Engine, project_id: &str, draft: ClipDraft) -> Project {
    let project = engine.add_clip(project_id, draft).unwrap();
    let clip = project.clips.last().unwrap().id.clone();
    engine
        .set_framing_mode(project_id, &[clip], FramingMode::Manual, false)
        .unwrap()
}

/// Generates one clip and returns what became of it, launch included.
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

pub fn draft(title: &str, start: f64, end: f64) -> ClipDraft {
    ClipDraft {
        title: title.to_owned(),
        start,
        end,
    }
}

/// Writes the smallest complete whisper.cpp model: every section of the format, with one
/// token and one tensor. It is well formed, but it cannot transcribe anything.
pub fn write_model(dir: &Path, vocabulary: i32) -> PathBuf {
    let mut bytes = b"lmgg".to_vec();
    let numbers = |values: &[i32]| {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    bytes.extend(numbers(&[
        vocabulary, 1500, 512, 8, 6, 448, 384, 6, 4, 80, 1,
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

/// A project with three clips that have the same title.
pub async fn three_clips() -> Scene {
    let scene = Scene::new(generate_video, 0.0, 0.5).await;
    let id = &scene.project.id;
    add_manual_clip(&scene.engine, id, draft("Le but", 0.5, 1.0));
    let project = add_manual_clip(&scene.engine, id, draft("Le but", 1.0, 1.5));
    Scene { project, ..scene }
}

pub fn manual(position: f64) -> Framing {
    Framing {
        mode: FramingMode::Manual,
        position,
        split_screen: false,
        corrections: vec![],
        gaming: GamingSettings::default(),
    }
}

/// Moves the zone of the clip at this position of the list.
pub fn set_position(scene: &Scene, index: usize, position: f64) -> Project {
    let clip = std::slice::from_ref(&scene.project.clips[index].id);
    scene
        .engine
        .set_framing(&scene.project.id, clip, manual(position))
        .unwrap()
}

pub fn ids(scene: &Scene) -> Vec<String> {
    let clips = scene.project.clips.iter();
    clips.map(|clip| clip.id.clone()).collect()
}

pub fn jobs(scene: &Scene) -> Vec<Job> {
    scene.engine.jobs().borrow().clone()
}

pub fn export(job: &Job) -> &Export {
    match &job.state {
        JobState::Finished { export } => export,
        state => panic!("{state:?}"),
    }
}

/// Calls `act` with the jobs at each change, until none is waiting or running.
pub async fn follow(engine: &Engine, mut act: impl FnMut(&[Job])) {
    let mut jobs = engine.jobs();
    loop {
        jobs.changed().await.unwrap();
        let current = jobs.borrow_and_update().clone();
        act(&current);
        let active = |job: &Job| matches!(job.state, JobState::Waiting | JobState::Running { .. });
        if !current.iter().any(active) {
            return;
        }
    }
}

/// Launches all the clips of the scene, and calls `act` at each change.
pub async fn launch(scene: &Scene, act: impl FnMut(&[Job])) {
    let ids = ids(scene);
    let batch = scene.engine.generate_clips(&scene.project.id, &ids);
    let (launched, ()) = tokio::join!(batch, follow(&scene.engine, act));
    launched.unwrap();
}

pub fn status(job: &Job) -> &'static str {
    match job.state {
        JobState::Waiting => "waiting",
        JobState::Running { .. } => "running",
        JobState::Finished { .. } => "finished",
        JobState::Failed { .. } => "failed",
        JobState::Cancelled => "cancelled",
    }
}
