//! Des visages simulés, et des vidéos dont la luminosité indique la position dans l'image.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use clippy_lib::engine::{Engine, Face, FaceDetector, FramingMode, Image, Project, Step};

use super::{Scene, find_tool, generate, ids};

/// Finds the faces that a function gives for each image, and counts the images.
struct Simulated<F> {
    faces: F,
    images: Arc<AtomicUsize>,
}

impl<F: Fn(&Image) -> Result<Vec<Face>, String> + Send + Sync> FaceDetector for Simulated<F> {
    fn detect(&self, image: &Image) -> Result<Vec<Face>, String> {
        self.images.fetch_add(1, Ordering::SeqCst);
        (self.faces)(image)
    }
}

/// A face centred at `x`, from 0 to 1, whose height is a fraction of the one of the image.
pub fn face(x: f64, height: f64) -> Face {
    let width = height * 9.0 / 16.0;
    Face {
        left: x - width / 2.0,
        top: 0.3,
        width,
        height,
        mouth: Some(0.1),
    }
}

/// Someone whose mouth opens and closes while `speaks`, about four times per second.
pub fn speaker(x: f64, height: f64, time: f64, speaks: bool) -> Face {
    let opening = if speaks {
        0.1 * (time * 25.0).sin()
    } else {
        0.0
    };
    Face {
        mouth: Some(0.1 + opening),
        ..face(x, height)
    }
}

/// Black on the left, white on the right.
pub const RAMP: &str = "geq=lum=16+219*X/W:cb=128:cr=128";

/// Without any sound.
pub fn generate_ramp(seconds: f64, output: PathBuf) -> PathBuf {
    generate(
        &format!(
            "-f lavfi -i color=s=640x360:r=25:d={seconds} -vf {RAMP} \
             -c:v libx264 -preset ultrafast -pix_fmt yuv420p"
        ),
        output,
    )
}

/// The middle of the zone shown by each image of an export, from 0 to 1 in the source.
pub fn centres(export: &Path) -> Vec<f64> {
    let output = Command::new(find_tool("ffmpeg"))
        .args(["-v", "error", "-i"])
        .arg(export)
        .args([
            "-vf",
            "scale=1:1:flags=area,format=yuv420p",
            "-f",
            "rawvideo",
        ])
        .arg("-")
        .output()
        .unwrap();
    // One byte of brightness, from 16 to 235, then two of colour.
    let images = output.stdout.chunks(3);
    images
        .map(|image| (f64::from(image[0]) - 16.0) / 219.0)
        .collect()
}

#[track_caller]
pub fn assert_close(centre: f64, expected: f64) {
    assert!(
        (centre - expected).abs() < 0.015,
        "{centre} au lieu de {expected}"
    );
}

/// Makes these clips automatic, in split screen.
pub fn set_split(scene: &Scene, clips: &[String]) -> Project {
    let id = &scene.project.id;
    let automatic = FramingMode::Automatic;
    let engine = &scene.engine;
    engine.set_framing_mode(id, clips, automatic, true).unwrap()
}

/// A scene with one automatic clip, in split screen or not, and the number of images given to the detection.
pub async fn with_faces(
    split_screen: bool,
    video: impl FnOnce(PathBuf) -> PathBuf,
    (start, end): (f64, f64),
    faces: impl Fn(&Image) -> Result<Vec<Face>, String> + Send + Sync + 'static,
) -> (Scene, Arc<AtomicUsize>) {
    let images = Arc::new(AtomicUsize::new(0));
    let scene = Scene::new(video, start, end).await;
    let engine = simulate(scene.engine, faces, &images);
    let scene = Scene { engine, ..scene };
    let project = if split_screen {
        set_split(&scene, &ids(&scene))
    } else {
        set_mode(&scene, &ids(&scene), FramingMode::Automatic)
    };
    (Scene { project, ..scene }, images)
}

pub fn simulate(
    engine: Engine,
    faces: impl Fn(&Image) -> Result<Vec<Face>, String> + Send + Sync + 'static,
    images: &Arc<AtomicUsize>,
) -> Engine {
    engine.with_face_detector(Simulated {
        faces,
        images: images.clone(),
    })
}

/// Without any split screen.
pub fn set_mode(scene: &Scene, clips: &[String], mode: FramingMode) -> Project {
    let id = &scene.project.id;
    scene
        .engine
        .set_framing_mode(id, clips, mode, false)
        .unwrap()
}

pub fn data_dir(scene: &Scene) -> PathBuf {
    scene.exports.with_file_name("data")
}

/// The measured steps of the clip at this position.
pub fn steps(scene: &Scene, index: usize) -> Vec<Step> {
    let measures = scene.engine.measures(&scene.project.id).unwrap();
    let id = &scene.project.clips[index].id;
    let clip = measures.clips.iter().find(|clip| clip.clip_id == *id);
    clip.unwrap().steps.iter().map(|step| step.step).collect()
}
