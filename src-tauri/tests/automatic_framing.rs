//! Tests du cadrage automatique, écrits à travers la façade du moteur, avec le vrai FFmpeg.
//! Les visages sont simulés, sauf dans le test du vrai Vision, lancé à la demande. La
//! luminosité des sources indique la position dans l'image : celle d'un export dit donc
//! quelle zone il montre.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use clippy_lib::engine::{
    Engine, Face, FaceDetector, Framing, FramingMode, GenerationError, Image, ImportMode, JobState,
    Language, Progress, Project, ProjectError, Step, SubtitleSettings, Transcriber, Transcription,
};
use common::{
    Scene, draft, export, files, find_tool, generate, generate_clip, ids, jobs, launch, manual,
    open_engine, set_position, status,
};

/// The sources are 640 × 360: this is the width of the zone, compared with the image.
const ZONE: f64 = 202.5 / 640.0;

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
fn face(x: f64, height: f64) -> Face {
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
fn speaker(x: f64, height: f64, time: f64, speaks: bool) -> Face {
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
const RAMP: &str = "geq=lum=16+219*X/W:cb=128:cr=128";

/// Without any sound.
fn generate_ramp(seconds: f64, output: PathBuf) -> PathBuf {
    generate(
        &format!(
            "-f lavfi -i color=s=640x360:r=25:d={seconds} -vf {RAMP} \
             -c:v libx264 -preset ultrafast -pix_fmt yuv420p"
        ),
        output,
    )
}

/// A scene with one automatic clip, and the number of images given to the detection.
async fn automatic(
    video: impl FnOnce(PathBuf) -> PathBuf,
    (start, end): (f64, f64),
    faces: impl Fn(&Image) -> Result<Vec<Face>, String> + Send + Sync + 'static,
) -> (Scene, Arc<AtomicUsize>) {
    let images = Arc::new(AtomicUsize::new(0));
    let scene = Scene::new(video, start, end).await;
    let engine = simulate(scene.engine, faces, &images);
    let scene = Scene { engine, ..scene };
    let project = set_mode(&scene, &ids(&scene), FramingMode::Automatic);
    (Scene { project, ..scene }, images)
}

fn simulate(
    engine: Engine,
    faces: impl Fn(&Image) -> Result<Vec<Face>, String> + Send + Sync + 'static,
    images: &Arc<AtomicUsize>,
) -> Engine {
    engine.with_face_detector(Simulated {
        faces,
        images: images.clone(),
    })
}

fn set_mode(scene: &Scene, clips: &[String], mode: FramingMode) -> Project {
    let id = &scene.project.id;
    scene.engine.set_framing_mode(id, clips, mode).unwrap()
}

/// The middle of the zone shown by each image of an export, from 0 to 1 in the source.
fn centres(export: &Path) -> Vec<f64> {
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
fn assert_close(centre: f64, expected: f64) {
    assert!(
        (centre - expected).abs() < 0.015,
        "{centre} au lieu de {expected}"
    );
}

#[tokio::test]
async fn the_zone_follows_a_moving_face_without_trembling() {
    // The detection hesitates by a few pixels from an image to the next one.
    let path = |time: f64| 0.3 + 0.2 * time;
    let faces = move |image: &Image| {
        let hesitation = if (image.time * 30.0).round() % 2.0 == 0.0 {
            0.01
        } else {
            -0.01
        };
        Ok(vec![face(path(image.time) + hesitation, 0.3)])
    };
    let (scene, images) = automatic(|output| generate_ramp(2.0, output), (0.0, 2.0), faces).await;

    let export = scene.generate(0).await.unwrap().path;

    let centres = centres(&export);
    assert_eq!(centres.len(), 60);
    assert_eq!(images.load(Ordering::SeqCst), 60);
    // Without any delay, once the movement is not smoothed by the ends of the clip.
    for (image, centre) in centres.iter().enumerate().skip(25).take(10) {
        assert_close(*centre, path(image as f64 / 30.0));
    }
    // It never goes back, beyond what the brightness can measure.
    for pair in centres.windows(2) {
        assert!(
            pair[1] - pair[0] > -0.005 && pair[1] - pair[0] < 0.015,
            "{centres:?}"
        );
    }
}

#[tokio::test]
async fn the_zone_never_leaves_the_image() {
    for (x, expected) in [(0.02, ZONE / 2.0), (0.98, 1.0 - ZONE / 2.0)] {
        let faces = move |_: &Image| Ok(vec![face(x, 0.3)]);
        let (scene, _) = automatic(|output| generate_ramp(1.0, output), (0.0, 0.5), faces).await;
        for centre in centres(&scene.generate(0).await.unwrap().path) {
            assert_close(centre, expected);
        }
    }
}

/// The brightness grows to the right, then to the left after `cut` seconds.
fn generate_two_shots(frame_rate: u32, cut: f64, output: PathBuf) -> PathBuf {
    let shot = |seconds: f64| format!("-f lavfi -i color=s=640x360:r={frame_rate}:d={seconds}");
    generate(
        &format!(
            "{} {} -filter_complex [0]{RAMP}[a];[1]{RAMP},hflip[b];[a][b]concat \
             -c:v libx264 -preset ultrafast -pix_fmt yuv420p",
            shot(cut),
            shot(3.0 - cut)
        ),
        output,
    )
}

/// Whether the brightness grows to the right.
fn is_first_shot(image: &Image) -> bool {
    image.pixels[0] < 128
}

#[tokio::test]
async fn the_framing_changes_exactly_on_a_cut_of_the_source() {
    // The clip starts between two images of the source, and the cut is rarely on an image of
    // the export.
    for (frame_rate, cut, start) in [
        (25, 1.48, 0.31),
        (50, 1.5, 0.35),
        (30, 1.2, 1.1),
        (60, 1.55, 0.2),
    ] {
        let faces = |image: &Image| {
            let x = if is_first_shot(image) { 0.3 } else { 0.8 };
            Ok(vec![face(x, 0.3)])
        };
        let video = |output| generate_two_shots(frame_rate, cut, output);
        let (scene, _) = automatic(video, (start, 2.6), faces).await;

        let centres = centres(&scene.generate(0).await.unwrap().path);

        // The second shot is reversed: with the framing of the other shot, the images would
        // have a brightness of 0.8 or 0.7.
        let first = centres.iter().take_while(|centre| **centre > 0.25).count();
        let expected = ((cut - start) * 30.0).round() as usize;
        assert!(
            first.abs_diff(expected) <= 1,
            "{first} au lieu de {expected}"
        );
        for centre in &centres[..first] {
            assert_close(*centre, 0.3);
        }
        for centre in &centres[first..] {
            assert_close(*centre, 0.2);
        }
    }
}

#[tokio::test]
async fn the_zone_stays_where_it_is_while_the_face_disappears() {
    // The face comes back at the same place, then disappears until the end.
    let faces = |image: &Image| {
        let seen = image.time < 0.8 || (1.4..2.0).contains(&image.time);
        Ok(if seen { vec![face(0.7, 0.3)] } else { vec![] })
    };
    let (scene, _) = automatic(|output| generate_ramp(3.0, output), (0.0, 3.0), faces).await;

    for centre in centres(&scene.generate(0).await.unwrap().path) {
        assert_close(centre, 0.7);
    }
}

#[tokio::test]
async fn the_zone_does_not_move_once_everybody_is_gone() {
    // The larger person left first.
    let faces = |image: &Image| {
        let mut faces = vec![];
        if image.time < 1.0 {
            faces.push(face(0.75, 0.4));
        }
        if image.time < 2.0 {
            faces.push(speaker(0.25, 0.15, image.time, true));
        }
        Ok(faces)
    };
    let (scene, _) = automatic(|output| generate_ramp(4.0, output), (0.0, 4.0), faces).await;

    for centre in centres(&scene.generate(0).await.unwrap().path) {
        assert_close(centre, 0.25);
    }
}

#[tokio::test]
async fn a_person_who_turns_away_for_a_moment_is_still_followed() {
    // Another person, smaller, is always there. The larger one comes back a bit further.
    let faces = |image: &Image| {
        let x = match image.time {
            ..1.2 => Some(0.3),
            2.1..3.8 => Some(0.36),
            _ => None,
        };
        let mut faces = vec![face(0.75, 0.17)];
        faces.extend(x.map(|x| face(x, 0.3)));
        Ok(faces)
    };
    let (scene, _) = automatic(|output| generate_ramp(3.8, output), (0.0, 3.8), faces).await;

    let centres = centres(&scene.generate(0).await.unwrap().path);

    assert_close(centres[50], 0.3);
    assert_close(centres[110], 0.36);
    for pair in centres.windows(2) {
        assert!((pair[1] - pair[0]).abs() < 0.015, "{centres:?}");
    }
}

#[tokio::test]
async fn a_change_of_light_just_before_a_cut_does_not_move_it() {
    // The first shot becomes brighter during its last three images.
    let video = |output| {
        generate(
            &format!(
                "-f lavfi -i color=s=640x360:r=30:d=1 -f lavfi -i color=s=640x360:r=30:d=1 \
                 -filter_complex [0]{RAMP},lutyuv=y=val+60:enable='gte(n\\,27)'[a];\
                 [1]{RAMP},hflip[b];[a][b]concat \
                 -c:v libx264 -preset ultrafast -pix_fmt yuv420p"
            ),
            output,
        )
    };
    let faces = |image: &Image| {
        let x = if is_first_shot(image) { 0.3 } else { 0.8 };
        Ok(vec![face(x, 0.3)])
    };
    let (scene, _) = automatic(video, (0.0, 2.0), faces).await;

    let centres = centres(&scene.generate(0).await.unwrap().path);

    assert_close(centres[26], 0.3);
    for centre in &centres[27..30] {
        assert_close(*centre, 0.3 + 60.0 / 219.0);
    }
    for centre in &centres[30..] {
        assert_close(*centre, 0.2);
    }
}

#[tokio::test]
async fn a_shot_without_any_face_uses_the_position_of_the_clip() {
    let faces = |image: &Image| {
        Ok(if is_first_shot(image) {
            vec![face(0.3, 0.3)]
        } else {
            vec![]
        })
    };
    let video = |output| generate_two_shots(25, 1.0, output);
    let (scene, images) = automatic(video, (0.0, 2.0), faces).await;

    for position in [0.0, 1.0] {
        scene
            .engine
            .set_framing(
                &scene.project.id,
                &ids(&scene),
                Framing {
                    mode: FramingMode::Automatic,
                    position,
                },
            )
            .unwrap();
        let centres = centres(&scene.generate(0).await.unwrap().path);
        assert_close(centres[10], 0.3);
        let zone = ZONE / 2.0 + position * (1.0 - ZONE);
        // The second shot is reversed.
        assert_close(centres[50], 1.0 - zone);
    }
    // Moving the zone does not ask for another analysis.
    assert_eq!(images.load(Ordering::SeqCst), 60);
}

#[tokio::test]
async fn the_largest_face_is_followed_when_nobody_speaks_and_the_small_ones_are_ignored() {
    let faces = |image: &Image| {
        let mut faces = vec![face(0.2, 0.085), face(0.4, 0.15), face(0.75, 0.25)];
        // Larger than all the others, but only for a moment.
        if image.time < 0.3 {
            faces.push(face(0.55, 0.4));
        }
        Ok(faces)
    };
    let (scene, _) = automatic(|output| generate_ramp(2.0, output), (0.0, 2.0), faces).await;
    for centre in centres(&scene.generate(0).await.unwrap().path) {
        assert_close(centre, 0.75);
    }

    // The public alone is like nobody.
    let far = |_: &Image| Ok(vec![face(0.75, 0.085)]);
    let engine = simulate(open_engine(&data_dir(&scene)), far, &Arc::default());
    let project = engine
        .add_clip(&scene.project.id, draft("Le public", 0.0, 0.5))
        .unwrap();
    let clip = project.clips[1].id.clone();
    let project = engine
        .set_framing_mode(&project.id, &[clip], FramingMode::Automatic)
        .unwrap();
    let export = generate_clip(&engine, &project, 1).await.unwrap();
    assert_close(centres(&export.path)[5], 0.5);
}

#[tokio::test]
async fn another_face_is_followed_once_the_speaker_is_gone() {
    let faces = |image: &Image| {
        let mut faces = vec![face(0.7, 0.2)];
        if image.time < 1.6 {
            faces.push(speaker(0.3, 0.4, image.time, true));
        }
        Ok(faces)
    };
    let (scene, _) = automatic(|output| generate_ramp(3.0, output), (0.0, 3.0), faces).await;

    let centres = centres(&scene.generate(0).await.unwrap().path);

    // At once, without going through the middle of the image.
    for (image, centre) in centres.iter().enumerate() {
        assert_close(*centre, if image < 48 { 0.3 } else { 0.7 });
    }
}

/// Checks who is shown: the position of a face, and the number of the image where the next
/// one takes its place. `tolerance` is in images.
#[track_caller]
fn assert_passages(centres: &[f64], expected: &[(f64, usize)], tolerance: usize) {
    let mut passages: Vec<(f64, usize)> = Vec::new();
    for (image, centre) in centres.iter().enumerate() {
        match passages.last_mut() {
            Some((shown, end)) if (*shown - centre).abs() < 0.015 => *end = image + 1,
            _ => passages.push((*centre, image + 1)),
        }
    }
    let matches = passages.len() == expected.len()
        && passages.iter().zip(expected).all(|(found, expected)| {
            (found.0 - expected.0).abs() < 0.015 && found.1.abs_diff(expected.1) <= tolerance
        });
    assert!(matches, "{passages:?} au lieu de {expected:?}");
}

#[tokio::test]
async fn the_zone_goes_to_the_person_who_speaks_in_a_clean_cut() {
    // The one on the right is larger, but listens first.
    let faces = |image: &Image| {
        let left = !(2.0..4.0).contains(&image.time);
        Ok(vec![
            speaker(0.25, 0.25, image.time, left),
            speaker(0.75, 0.3, image.time, !left),
        ])
    };
    let (scene, _) = automatic(|output| generate_ramp(6.0, output), (0.0, 6.0), faces).await;

    let centres = centres(&scene.generate(0).await.unwrap().path);

    // No image shows a zone between the two.
    assert_passages(&centres, &[(0.25, 60), (0.75, 120), (0.25, 180)], 8);
}

/// The sound is heard during the first half of each period of 0.8 s.
fn generate_ramp_with_pulses(output: PathBuf) -> PathBuf {
    generate(
        &format!(
            "-f lavfi -i color=s=640x360:r=25:d=4 \
             -f lavfi -i aevalsrc=0.5*sin(2764*t)*lt(mod(t\\,0.8)\\,0.4):d=4 -vf {RAMP} \
             -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac"
        ),
        output,
    )
}

#[tokio::test]
async fn the_lips_that_move_with_the_sound_are_those_of_the_speaker() {
    // The one on the right is a bit larger, but chews during the silences.
    let faces = |image: &Image| {
        let heard = image.time % 0.8 < 0.4;
        Ok(vec![
            speaker(0.25, 0.25, image.time, heard),
            speaker(0.75, 0.3, image.time, !heard),
        ])
    };
    let (scene, _) = automatic(generate_ramp_with_pulses, (0.0, 4.0), faces).await;
    let shown = centres(&scene.generate(0).await.unwrap().path);
    assert_passages(&shown, &[(0.25, 120)], 0);

    // Without any sound, only the faces decide.
    let (scene, _) = automatic(|output| generate_ramp(4.0, output), (0.0, 4.0), faces).await;
    let shown = centres(&scene.generate(0).await.unwrap().path);
    assert_passages(&shown, &[(0.75, 120)], 0);
}

#[tokio::test]
async fn a_face_that_is_badly_seen_does_not_pass_for_the_speaker() {
    // Someone in profile is found in one image out of two, with lips that are never the same.
    let faces = |image: &Image| {
        let number = (image.time * 30.0).round() as usize;
        let mut faces = vec![speaker(0.25, 0.3, image.time, true)];
        if number.is_multiple_of(2) {
            let mouth = Some(if number.is_multiple_of(4) { 0.0 } else { 0.3 });
            faces.push(Face {
                mouth,
                ..face(0.75, 0.3)
            });
        }
        Ok(faces)
    };
    let (scene, _) = automatic(|output| generate_ramp(3.0, output), (0.0, 3.0), faces).await;
    let shown = centres(&scene.generate(0).await.unwrap().path);
    assert_passages(&shown, &[(0.25, 90)], 0);
}

#[tokio::test]
async fn two_people_who_fit_in_the_zone_are_shown_together() {
    let faces = |image: &Image| {
        let left = image.time % 3.0 < 1.5;
        Ok(vec![
            speaker(0.42, 0.2, image.time, left),
            speaker(0.58, 0.2, image.time, !left),
        ])
    };
    let (scene, _) = automatic(|output| generate_ramp(4.5, output), (0.0, 4.5), faces).await;
    let shown = centres(&scene.generate(0).await.unwrap().path);
    assert_passages(&shown, &[(0.5, 135)], 0);
}

#[tokio::test]
async fn no_passage_is_shorter_than_a_second() {
    // The second person is alone in the image, but for 0.7 s only.
    let faces = |image: &Image| {
        let x = match image.time {
            ..2.0 => 0.2,
            2.0..2.7 => 0.8,
            _ => 0.5,
        };
        Ok(vec![speaker(x, 0.3, image.time, true)])
    };
    let (scene, _) = automatic(|output| generate_ramp(4.5, output), (0.0, 4.5), faces).await;

    let centres = centres(&scene.generate(0).await.unwrap().path);

    let passages: Vec<usize> = centres
        .chunk_by(|a, b| (a - b).abs() < 0.1)
        .map(<[f64]>::len)
        .collect();
    assert!(
        passages.len() == 2 && passages.iter().all(|images| *images >= 30),
        "{passages:?}"
    );
}

#[tokio::test]
async fn a_short_reaction_does_not_change_the_framing() {
    // The speaker is quiet during the reaction, then for longer.
    for (pause, reaction) in [(2.0..2.6, 2.0..2.6), (2.0..4.0, 2.8..3.2)] {
        let faces = move |image: &Image| {
            Ok(vec![
                speaker(0.25, 0.3, image.time, !pause.contains(&image.time)),
                speaker(0.75, 0.3, image.time, reaction.contains(&image.time)),
            ])
        };
        let (scene, _) = automatic(|output| generate_ramp(6.0, output), (0.0, 6.0), faces).await;
        let shown = centres(&scene.generate(0).await.unwrap().path);
        assert_passages(&shown, &[(0.25, 180)], 0);
    }
}

#[tokio::test]
async fn the_zone_stays_on_the_speaker_when_two_people_separate() {
    // Too late in the shot for another passage.
    let faces = |image: &Image| {
        let x = 0.58 + (image.time - 3.0).clamp(0.0, 0.3);
        Ok(vec![
            speaker(0.42, 0.2, image.time, true),
            speaker(x, 0.2, image.time, false),
        ])
    };
    let (scene, _) = automatic(|output| generate_ramp(3.8, output), (0.0, 3.8), faces).await;

    let centres = centres(&scene.generate(0).await.unwrap().path);

    assert_close(centres[45], 0.5);
    let last = centres[centres.len() - 1];
    assert!((last - 0.42).abs() < 0.04, "{last}");
}

fn data_dir(scene: &Scene) -> PathBuf {
    scene.exports.with_file_name("data")
}

fn centred_face(_: &Image) -> Result<Vec<Face>, String> {
    Ok(vec![face(0.5, 0.3)])
}

#[tokio::test]
async fn a_mode_is_applied_to_several_clips_and_leaves_their_positions() {
    let scene = common::three_clips().await;
    set_position(&scene, 0, 0.1);
    set_position(&scene, 2, 0.9);
    let id = &scene.project.id;
    let all = ids(&scene);

    let project = set_mode(&scene, &all, FramingMode::Automatic);

    let framings: Vec<_> = project.clips.iter().map(|clip| clip.framing).collect();
    let expected = [0.1, 0.5, 0.9].map(|position| Framing {
        mode: FramingMode::Automatic,
        position,
    });
    assert_eq!(framings, expected);
    let reopened = open_engine(&data_dir(&scene)).last_project();
    assert_eq!(reopened, Ok(Some(project.clone())));

    let with_unknown = [all[0].clone(), "unknown".to_owned()];
    let refused = scene
        .engine
        .set_framing_mode(id, &with_unknown, FramingMode::Manual);
    assert_eq!(refused, Err(ProjectError::ClipNotFound));
    assert_eq!(scene.engine.last_project(), Ok(Some(project)));

    let project = set_mode(&scene, &all, FramingMode::Manual);
    let framings: Vec<_> = project.clips.iter().map(|clip| clip.framing).collect();
    assert_eq!(framings, [manual(0.1), manual(0.5), manual(0.9)]);
}

/// The measured steps of the clip at this position.
fn steps(scene: &Scene, index: usize) -> Vec<Step> {
    let measures = scene.engine.measures(&scene.project.id).unwrap();
    let id = &scene.project.clips[index].id;
    let clip = measures.clips.iter().find(|clip| clip.clip_id == *id);
    clip.unwrap().steps.iter().map(|step| step.step).collect()
}

const WITH_ANALYSIS: [Step; 4] = [
    Step::Preparation,
    Step::Analysis,
    Step::Rendering,
    Step::Verification,
];
const WITHOUT_ANALYSIS: [Step; 3] = [Step::Preparation, Step::Rendering, Step::Verification];

/// Hears nobody.
struct Silence;

impl Transcriber for Silence {
    fn transcribe<'a>(&'a self, _: &'a Path, _: Language) -> Transcription<'a> {
        Box::pin(async { Ok(vec![]) })
    }
}

#[tokio::test]
async fn the_analysis_comes_before_the_transcription() {
    let video = |output| {
        generate(
            "-f lavfi -i testsrc2=s=640x360:r=25:d=1 -f lavfi -i sine=d=1 \
             -c:v libx264 -pix_fmt yuv420p -c:a aac",
            output,
        )
    };
    let (scene, _) = automatic(video, (0.0, 0.5), centred_face).await;
    let engine = scene.engine.with_transcriber(Silence);
    let subtitles = SubtitleSettings {
        enabled: true,
        ..SubtitleSettings::default()
    };
    engine.set_subtitles(&scene.project.id, subtitles).unwrap();
    let scene = Scene { engine, ..scene };

    scene.generate(0).await.unwrap();

    assert_eq!(
        steps(&scene, 0),
        [
            Step::Preparation,
            Step::Analysis,
            Step::Transcription,
            Step::Rendering,
            Step::Verification
        ]
    );
}

/// Adds a second clip, of half a second, with this mode.
fn add_clip(scene: Scene, mode: FramingMode) -> Scene {
    let clip = draft("Le deuxième", 0.5, 1.0);
    let project = scene.engine.add_clip(&scene.project.id, clip).unwrap();
    let project = set_mode(&scene, &[project.clips[1].id.clone()], mode);
    Scene { project, ..scene }
}

#[tokio::test]
async fn a_batch_mixes_the_modes_and_only_analyses_the_automatic_clips() {
    let faces = |_: &Image| Ok(vec![face(0.7, 0.3)]);
    let (scene, images) = automatic(|output| generate_ramp(1.0, output), (0.0, 0.5), faces).await;
    let scene = add_clip(scene, FramingMode::Manual);
    let mut ratios = Vec::new();

    launch(&scene, |jobs| {
        if let JobState::Running {
            progress: Progress::Analysis { ratio },
        } = jobs[0].state
        {
            ratios.push(ratio);
        }
    })
    .await;

    let jobs = jobs(&scene);
    assert_close(centres(&export(&jobs[0]).path)[5], 0.7);
    assert_close(centres(&export(&jobs[1]).path)[5], 0.5);
    assert_eq!(images.load(Ordering::SeqCst), 15);
    assert!(
        ratios.is_sorted() && ratios.iter().any(|ratio| *ratio > 0.0),
        "{ratios:?}"
    );
    assert_eq!(steps(&scene, 0), WITH_ANALYSIS);
    assert_eq!(steps(&scene, 1), WITHOUT_ANALYSIS);
}

#[tokio::test]
async fn an_image_that_is_not_wider_than_the_zone_is_not_analysed() {
    let video = |output| {
        generate(
            "-f lavfi -i testsrc2=s=360x640:r=25:d=1 -c:v libx264 -pix_fmt yuv420p",
            output,
        )
    };
    let (scene, images) = automatic(video, (0.0, 0.5), centred_face).await;

    scene.generate(0).await.unwrap();

    assert_eq!(images.load(Ordering::SeqCst), 0);
    assert_eq!(steps(&scene, 0), WITHOUT_ANALYSIS);
}

#[tokio::test]
async fn a_failed_analysis_is_explained_and_does_not_stop_the_other_clips() {
    let faces = |_: &Image| Err("Vision est indisponible".to_owned());
    let (scene, _) = automatic(|output| generate_ramp(1.0, output), (0.0, 0.5), faces).await;
    let scene = add_clip(scene, FramingMode::Manual);

    launch(&scene, |_| {}).await;

    let jobs = jobs(&scene);
    let JobState::Failed { error, log } = &jobs[0].state else {
        panic!("{:?}", jobs[0].state);
    };
    assert!(matches!(error, GenerationError::AnalysisFailed { log } if log.contains("Vision")));
    assert!(log.contains("analyse du cadrage") && log.contains("Vision est indisponible"));
    assert_eq!(status(&jobs[1]), "finished");
    assert_eq!(files(&scene.exports), ["002_le-deuxieme.mp4"]);
    assert_eq!(steps(&scene, 0), [Step::Preparation, Step::Analysis]);
}

#[tokio::test]
async fn a_clip_is_cancelled_during_its_analysis() {
    // Slow enough to last much longer than the test.
    let faces = |_: &Image| {
        std::thread::sleep(Duration::from_millis(200));
        Ok(vec![])
    };
    let (scene, images) = automatic(|output| generate_ramp(20.0, output), (0.0, 20.0), faces).await;
    let scene = add_clip(scene, FramingMode::Manual);
    let first = &scene.project.clips[0].id;

    launch(&scene, |jobs| {
        let progress = match &jobs[0].state {
            JobState::Running { progress } => *progress,
            _ => return,
        };
        if matches!(progress, Progress::Analysis { ratio } if ratio > 0.0) {
            scene.engine.cancel_clip(first);
        }
    })
    .await;

    let statuses: Vec<_> = jobs(&scene).iter().map(status).collect();
    assert_eq!(statuses, ["cancelled", "finished"]);
    assert_eq!(files(&scene.exports), ["002_le-deuxieme.mp4"]);
    // The detection stopped with the clip.
    let analysed = images.load(Ordering::SeqCst);
    assert!(analysed < 20, "{analysed}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(images.load(Ordering::SeqCst), analysed);
}

#[tokio::test]
async fn an_analysis_is_used_again_until_the_source_or_the_limits_change() {
    let (scene, images) = automatic(
        |output| generate_ramp(1.0, output),
        (0.0, 0.5),
        centred_face,
    )
    .await;
    let id = &scene.project.id;
    let clip = scene.project.clips[0].id.clone();
    let analysed = || images.swap(0, Ordering::SeqCst);
    scene.generate(0).await.unwrap();
    assert_eq!(analysed(), 15);
    assert_eq!(steps(&scene, 0), WITH_ANALYSIS);

    // Neither another title, nor another mode in the meantime, nor a restart.
    let engine = simulate(open_engine(&data_dir(&scene)), centred_face, &images);
    engine
        .update_clip(id, &clip, draft("Autre", 0.0, 0.5))
        .unwrap();
    let one = std::slice::from_ref(&clip);
    engine
        .set_framing_mode(id, one, FramingMode::Manual)
        .unwrap();
    engine
        .set_framing_mode(id, one, FramingMode::Automatic)
        .unwrap();
    generate_clip(&engine, &scene.project, 0).await.unwrap();
    assert_eq!(analysed(), 0);
    assert_eq!(steps(&scene, 0), WITHOUT_ANALYSIS);

    // Other limits, even with the same duration.
    engine
        .update_clip(id, &clip, draft("Autre", 0.1, 0.6))
        .unwrap();
    generate_clip(&engine, &scene.project, 0).await.unwrap();
    assert_eq!(analysed(), 15);

    // Another video at the same place.
    generate_ramp(1.2, scene.project.source.path.clone());
    generate_clip(&engine, &scene.project, 0).await.unwrap();
    assert_eq!(analysed(), 15);
}

#[tokio::test]
async fn a_removed_clip_leaves_no_analysis() {
    let (scene, _) = automatic(
        |output| generate_ramp(1.0, output),
        (0.0, 0.5),
        centred_face,
    )
    .await;
    let scene = add_clip(scene, FramingMode::Automatic);
    let id = &scene.project.id;
    launch(&scene, |_| {}).await;
    let analyses = data_dir(&scene).join("analyses");
    assert_eq!(files(&analyses).len(), 2);

    scene.engine.delete_clip(id, &ids(&scene)[0]).unwrap();
    assert_eq!(files(&analyses), [format!("{}.json", ids(&scene)[1])]);

    let list = r#"{"clips": [{"start": 0, "end": 1}]}"#;
    scene
        .engine
        .import_clips(id, list, ImportMode::Replace)
        .unwrap();
    assert_eq!(files(&analyses), [""; 0]);
}

/// Follows the faces of a real video, given with the limits of the clip in seconds:
///
/// `CLIPPY_FACES_VIDEO=video.mp4 CLIPPY_FACES_CLIP=12-20 pnpm test --test automatic_framing
/// -- --ignored --nocapture`. The export is kept, to be watched.
#[tokio::test]
#[ignore = "uses the real Vision framework on a local video"]
async fn the_real_vision_finds_the_faces_of_a_video() {
    let video = std::env::var_os("CLIPPY_FACES_VIDEO").expect("CLIPPY_FACES_VIDEO est absent");
    let limits = std::env::var("CLIPPY_FACES_CLIP").expect("CLIPPY_FACES_CLIP est absent");
    let (start, end) = limits.split_once('-').expect("12-20 est attendu");
    let (start, end) = (start.parse().unwrap(), end.parse().unwrap());
    // The video is only read.
    let scene = Scene::new(|_| video.into(), start, end).await;
    let project = set_mode(&scene, &ids(&scene), FramingMode::Automatic);
    let scene = Scene { project, ..scene };

    let export = scene.generate(0).await.unwrap().path;

    let measures = scene.engine.measures(&scene.project.id).unwrap();
    println!("{:?}", measures.clips[0].steps);
    let kept = std::env::temp_dir().join(format!("clippy-visages-{limits}.mp4"));
    std::fs::copy(&export, &kept).unwrap();
    println!("{}", kept.display());
    let analyses = data_dir(&scene).join("analyses");
    let saved = std::fs::read_to_string(analyses.join(&files(&analyses)[0])).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&saved).unwrap();
    let segments = saved["analysis"]["segments"].as_array().unwrap();
    for segment in segments {
        let position = |list: &serde_json::Value| list.as_array().map(|list| list[0].clone());
        println!(
            "{} images, {:?}",
            segment["images"],
            position(&segment["positions"])
        );
    }
    assert!(
        segments
            .iter()
            .any(|segment| segment["positions"].is_array())
    );
}
