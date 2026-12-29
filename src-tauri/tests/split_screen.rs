//! Tests de l'écran partagé, écrits à travers la façade du moteur, avec le vrai FFmpeg et des
//! visages simulés. Dans les sources, la luminosité indique la position horizontale et une
//! couleur la position verticale : on sait donc quelle zone montre chaque moitié.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;

use clippy_lib::engine::{
    Clip, CorrectedView, Face, FramingCorrection, FramingLayout, FramingMode, Image, IntroSettings,
    Language, SubtitleSettings, SubtitleStyle, Transcriber, Transcription, Word,
};
use common::faces::{face, set_mode, set_split, speaker, with_faces};
use common::{Scene, draft, export, find_tool, generate, ids, jobs, launch};

/// Black on the left, white on the right, and more and more blue from top to bottom.
const PLANE: &str = "geq=lum=16+219*X/W:cb=16+224*Y/H:cr=128";

/// 640 × 360, without any sound.
fn generate_plane(seconds: f64, output: PathBuf) -> PathBuf {
    generate(
        &format!(
            "-f lavfi -i color=s=640x360:r=25:d={seconds} -vf {PLANE} \
             -c:v libx264 -preset ultrafast -pix_fmt yuv420p"
        ),
        output,
    )
}

/// A scene with one clip in split screen, which lasts as long as its source.
async fn split(seconds: f64, faces: impl Fn(&Image) -> Vec<Face> + Send + Sync + 'static) -> Scene {
    let video = |output| generate_plane(seconds, output);
    let faces = move |image: &Image| Ok(faces(image));
    let (scene, _) = with_faces(true, video, (0.0, seconds), faces).await;
    scene
}

/// A part of the source, in fractions of its image.
#[derive(Debug, Clone, Copy)]
struct Zone {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

impl Zone {
    fn middle(&self) -> f64 {
        (self.left + self.right) / 2.0
    }

    /// In a source of 640 × 360.
    fn ratio(&self) -> f64 {
        (self.right - self.left) * 640.0 / ((self.bottom - self.top) * 360.0)
    }

    fn contains(&self, x: f64) -> bool {
        (self.left..self.right).contains(&x)
    }
}

/// The zones shown by the two halves of each image of an export: the top one, then the bottom
/// one. Without any split, they are the two halves of the same zone.
fn halves(export: &Path) -> Vec<[Zone; 2]> {
    const SIDE: usize = 16;
    let output = Command::new(find_tool("ffmpeg"))
        .args(["-v", "error", "-i"])
        .arg(export)
        .args(["-vf", "scale=16:32:flags=area,format=yuv444p"])
        .args(["-f", "rawvideo", "-"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let plane = 2 * SIDE * SIDE;
    let images = output.stdout.chunks(3 * plane);
    images
        .map(|image| {
            [0, SIDE].map(|first_row| {
                let row = |plane_index: usize, row: usize| {
                    let start = plane_index * plane + (first_row + row) * SIDE;
                    &image[start..start + SIDE]
                };
                let across = |column: usize| {
                    let sum: f64 = (2..14).map(|line| f64::from(row(0, line)[column])).sum();
                    (sum / 12.0 - 16.0) / 219.0
                };
                let down = |line: usize| {
                    let sum: f64 = row(1, line).iter().map(|value| f64::from(*value)).sum();
                    (sum / SIDE as f64 - 16.0) / 224.0
                };
                // From the middle of two cells to the edges. The first and the last ones are
                // left out: the other half and the edges of the image touch them.
                let edges = |a: f64, b: f64| {
                    let cell = (b - a) / 11.0;
                    (a - 2.5 * cell, b + 2.5 * cell)
                };
                let (left, right) = edges(across(2), across(13));
                let (top, bottom) = edges(down(2), down(13));
                Zone {
                    left,
                    right,
                    top,
                    bottom,
                }
            })
        })
        .collect()
}

/// Whether the image shows two zones one above the other, both of the format of a half.
fn is_split([top, bottom]: &[Zone; 2]) -> bool {
    [top, bottom]
        .iter()
        .all(|zone| (zone.ratio() - 9.0 / 8.0).abs() < 0.06)
        && (top.left - bottom.left).abs() > 0.02
}

#[tokio::test]
async fn each_half_shows_one_of_the_two_people_with_the_left_one_above() {
    // The one on the right speaks, and is larger.
    let scene = split(2.0, |image| {
        vec![
            speaker(0.75, 0.3, image.time, true),
            speaker(0.2, 0.2, image.time, false),
        ]
    })
    .await;

    let halves = halves(&scene.generate(0).await.unwrap().path);

    assert_eq!(halves.len(), 60);
    for image in &halves {
        let [top, bottom] = image;
        assert!(is_split(image), "{image:?}");
        assert!(top.contains(0.2) && !top.contains(0.75), "{image:?}");
        assert!(bottom.contains(0.75) && !bottom.contains(0.2), "{image:?}");
        // As large as possible: the whole height, as nothing prevents it.
        assert!(top.bottom - top.top > 0.95, "{image:?}");
        assert!(bottom.bottom - bottom.top > 0.95, "{image:?}");
    }
}

/// Checks where each passage ends: whether it is split, and the number of the next
/// image. `tolerance` is in images.
#[track_caller]
fn assert_passages(halves: &[[Zone; 2]], expected: &[(bool, usize)], tolerance: usize) {
    let mut end = 0;
    let found: Vec<(bool, usize)> = halves
        .chunk_by(|a, b| is_split(a) == is_split(b))
        .map(|images| {
            end += images.len();
            (is_split(&images[0]), end)
        })
        .collect();
    let matches = found.len() == expected.len()
        && found.iter().zip(expected).all(|(found, expected)| {
            found.0 == expected.0 && found.1.abs_diff(expected.1) <= tolerance
        });
    assert!(matches, "{found:?} au lieu de {expected:?}");
}

/// The middle of the zone of an image that is not split.
#[track_caller]
fn assert_full([top, bottom]: &[Zone; 2], x: f64) {
    for half in [top, bottom] {
        assert!((half.middle() - x).abs() < 0.02, "{half:?} au lieu de {x}");
    }
}

#[tokio::test]
async fn an_image_with_a_single_person_stays_in_full_screen() {
    let scene = split(1.5, |image| vec![speaker(0.7, 0.3, image.time, true)]).await;
    let halves = halves(&scene.generate(0).await.unwrap().path);
    assert_passages(&halves, &[(false, 45)], 0);
    assert_full(&halves[20], 0.7);
}

#[tokio::test]
async fn nobody_is_waited_for_in_an_empty_half() {
    // The second person arrives, then leaves.
    let scene = split(6.0, |image| {
        let mut faces = vec![speaker(0.75, 0.3, image.time, true)];
        if (2.0..4.0).contains(&image.time) {
            faces.push(face(0.2, 0.3));
        }
        faces
    })
    .await;
    let halves = halves(&scene.generate(0).await.unwrap().path);
    assert_passages(&halves, &[(false, 60), (true, 120), (false, 180)], 1);
    assert_full(&halves[30], 0.75);
    assert!(halves[90][0].contains(0.2) && halves[90][1].contains(0.75));
    assert_full(&halves[150], 0.75);
}

#[tokio::test]
async fn the_two_most_active_people_are_kept_and_nobody_is_seen_twice() {
    // The one in the middle listens, and is larger than the others.
    let scene = split(3.0, |image| {
        vec![
            face(0.5, 0.35),
            speaker(0.15, 0.2, image.time, image.time < 1.5),
            speaker(0.85, 0.2, image.time, image.time >= 1.5),
        ]
    })
    .await;
    let halves = halves(&scene.generate(0).await.unwrap().path);
    assert_passages(&halves, &[(true, 90)], 0);
    for [top, bottom] in &halves {
        assert!(top.contains(0.15) && !top.contains(0.85), "{top:?}");
        assert!(
            bottom.contains(0.85) && !bottom.contains(0.15),
            "{bottom:?}"
        );
        let middle = [top, bottom].map(|half| half.contains(0.5));
        assert_ne!(middle, [true, true], "{top:?} {bottom:?}");
    }
}

#[tokio::test]
async fn someone_who_speaks_a_little_is_preferred_to_someone_silent() {
    let scene = split(2.0, |image| {
        let quiet = speaker(0.85, 0.25, image.time, true);
        vec![
            speaker(0.15, 0.3, image.time, true),
            Face {
                mouth: quiet.mouth.map(|mouth| 0.1 + (mouth - 0.1) / 6.0),
                ..quiet
            },
            face(0.5, 0.25),
        ]
    })
    .await;
    let halves = halves(&scene.generate(0).await.unwrap().path);
    assert_passages(&halves, &[(true, 60)], 0);
    let [top, bottom] = &halves[30];
    assert!(top.contains(0.15) && bottom.contains(0.85), "{bottom:?}");
}

#[tokio::test]
async fn a_short_shot_is_split_even_if_a_face_is_found_late() {
    let scene = split(1.0, |image| {
        let mut faces = vec![speaker(0.2, 0.3, image.time, true)];
        if image.time > 0.08 {
            faces.push(face(0.8, 0.3));
        }
        faces
    })
    .await;
    let halves = halves(&scene.generate(0).await.unwrap().path);
    assert_passages(&halves, &[(true, 30)], 0);
}

#[tokio::test]
async fn a_face_is_not_cut_when_the_camera_comes_closer() {
    // The small zones of the beginning do not suit the large faces of the end.
    let size = |time: f64| 0.12 + 0.3 * ((time - 2.0) / 0.5).clamp(0.0, 1.0);
    let scene = split(4.0, move |image| {
        let near = ((image.time - 2.0) / 0.5).clamp(0.0, 1.0);
        [0.41 - 0.21 * near, 0.59 + 0.21 * near]
            .map(|x| speaker(x, size(image.time), image.time, true))
            .into()
    })
    .await;
    let halves = halves(&scene.generate(0).await.unwrap().path);
    for (image, halves) in halves
        .iter()
        .enumerate()
        .filter(|(_, image)| is_split(image))
    {
        for half in halves {
            let height = half.bottom - half.top;
            assert!(height > 1.4 * size(image as f64 / 30.0), "{image} {half:?}");
        }
    }
}

#[tokio::test]
async fn each_person_keeps_the_same_half_during_a_shot() {
    // The one on the left goes away for a while, and comes back further to the right than the
    // other one, who has moved to the left.
    let scene = split(7.0, |image| {
        let mut faces = vec![speaker(
            0.75 - 0.6 * ((image.time - 2.0) / 3.0).clamp(0.0, 1.0),
            0.25,
            image.time,
            true,
        )];
        if image.time < 2.0 {
            faces.push(face(0.2, 0.25));
        } else if image.time >= 5.0 {
            faces.push(face(0.8, 0.25));
        }
        faces
    })
    .await;
    let halves = halves(&scene.generate(0).await.unwrap().path);
    assert_passages(&halves, &[(true, 60), (false, 150), (true, 210)], 1);
    // The speaker is always below.
    assert!(halves[30][1].contains(0.75) && !halves[30][0].contains(0.75));
    assert!(halves[180][1].contains(0.15) && !halves[180][0].contains(0.15));
}

#[tokio::test]
async fn two_people_too_close_to_be_separated_stay_in_full_screen() {
    let scene = split(1.5, |image| {
        vec![
            speaker(0.45, 0.3, image.time, true),
            speaker(0.6, 0.3, image.time, false),
        ]
    })
    .await;
    let halves = halves(&scene.generate(0).await.unwrap().path);
    assert_passages(&halves, &[(false, 45)], 0);
}

#[tokio::test]
async fn each_half_is_smaller_and_follows_its_face_when_people_are_close() {
    // They nod slowly: the zones are smaller than the image, and follow the faces down.
    let level = |time: f64| 0.3 + 0.05 * time;
    let scene = split(2.0, move |image| {
        [0.4, 0.6]
            .map(|x| Face {
                top: level(image.time),
                ..speaker(x, 0.15, image.time, true)
            })
            .into()
    })
    .await;
    let halves = halves(&scene.generate(0).await.unwrap().path);
    assert_passages(&halves, &[(true, 60)], 0);
    for (image, [top, bottom]) in halves.iter().enumerate().skip(20).take(20) {
        let middle = level(image as f64 / 30.0) + 0.075;
        for (half, mine, other) in [(top, 0.4, 0.6), (bottom, 0.6, 0.4)] {
            let across = (mine - half.left) / (half.right - half.left);
            assert!((0.38..0.62).contains(&across), "{across} {half:?}");
            assert!(!half.contains(other), "{half:?}");
            let place = (middle - half.top) / (half.bottom - half.top);
            assert!((0.4..0.5).contains(&place), "{place} {half:?}");
        }
    }
}

#[tokio::test]
async fn a_short_absence_does_not_interrupt_the_split_screen() {
    // One of them is another person for the engine after more than a second.
    for absence in [2.0..2.5, 2.0..2.9] {
        let scene = split(5.0, move |image| {
            let mut faces = vec![speaker(0.2, 0.3, image.time, true)];
            if !absence.contains(&image.time) {
                faces.push(face(0.8, 0.3));
            }
            faces
        })
        .await;
        let halves = halves(&scene.generate(0).await.unwrap().path);
        assert_passages(&halves, &[(true, 150)], 0);
    }
}

#[tokio::test]
async fn no_framing_is_shorter_than_a_second() {
    // They come close to each other for a moment: they cannot be separated any more.
    let scene = split(6.0, |image| {
        let close = (2.6..3.0).contains(&image.time);
        vec![
            speaker(0.25, 0.25, image.time, true),
            face(if close { 0.36 } else { 0.41 }, 0.1),
            speaker(if close { 0.4 } else { 0.8 }, 0.25, image.time, false),
        ]
    })
    .await;
    let halves = halves(&scene.generate(0).await.unwrap().path);
    let lengths: Vec<usize> = halves
        .chunk_by(|a, b| is_split(a) == is_split(b))
        .map(<[_]>::len)
        .collect();
    assert!(lengths.iter().all(|images| *images >= 30), "{lengths:?}");
}

/// The brightness grows to the right, then to the left after `cut` seconds.
fn generate_two_shots(cut: f64, seconds: f64, output: PathBuf) -> PathBuf {
    let shot = |seconds: f64| format!("-f lavfi -i color=s=640x360:r=30:d={seconds}");
    generate(
        &format!(
            "{} {} -filter_complex [0]{PLANE}[a];[1]{PLANE},hflip[b];[a][b]concat \
             -c:v libx264 -preset ultrafast -pix_fmt yuv420p",
            shot(cut),
            shot(seconds - cut)
        ),
        output,
    )
}

#[tokio::test]
async fn the_split_screen_stops_exactly_on_a_cut() {
    // Only one person in the second shot.
    let faces = |image: &Image| {
        // The green tells the brightness, whatever the other colours are.
        Ok(if image.pixels[1] < 128 {
            vec![face(0.2, 0.3), speaker(0.8, 0.3, image.time, true)]
        } else {
            vec![face(0.8, 0.3)]
        })
    };
    let video = |output| generate_two_shots(1.5, 3.0, output);
    let (scene, _) = with_faces(true, video, (0.0, 3.0), faces).await;
    let halves = halves(&scene.generate(0).await.unwrap().path);
    assert_passages(&halves, &[(true, 45), (false, 90)], 0);
    // The second shot is reversed.
    assert_full(&halves[45], 0.2);
}

#[tokio::test]
async fn the_modes_are_mixed_in_a_batch_and_share_the_analysis() {
    let video = |output| generate_plane(1.0, output);
    let faces = |image: &Image| Ok(vec![face(0.2, 0.2), speaker(0.8, 0.3, image.time, true)]);
    let (scene, images) = with_faces(true, video, (0.0, 1.0), faces).await;
    let id = &scene.project.id;
    for title in ["En automatique", "À la main"] {
        scene.engine.add_clip(id, draft(title, 0.0, 1.0)).unwrap();
    }
    let project = scene.engine.open_project(id).unwrap();
    let scene = Scene { project, ..scene };
    let clips = ids(&scene);
    set_mode(&scene, &clips[2..], FramingMode::Manual);

    launch(&scene, |_| {}).await;

    let shown = jobs(&scene);
    let shown = shown.iter().map(|job| halves(&export(job).path)[10]);
    let [split, automatic, manual] = shown.collect::<Vec<_>>()[..] else {
        panic!("three exports were expected");
    };
    assert!(is_split(&split), "{split:?}");
    assert_full(&automatic, 0.8);
    assert_full(&manual, 0.5);
    assert_eq!(images.load(Ordering::SeqCst), 60);

    // One choice for all the clips: the second one does not need another analysis.
    let project = set_split(&scene, &clips);
    let split =
        |clip: &Clip| clip.framing.mode == FramingMode::Automatic && clip.framing.split_screen;
    assert!(project.clips.iter().all(split));
    let export = scene.generate(1).await.unwrap();
    assert!(is_split(&halves(&export.path)[10]));
    assert_eq!(images.load(Ordering::SeqCst), 60);
}

struct FixedWords(Vec<Word>);

impl Transcriber for FixedWords {
    fn transcribe<'a>(&'a self, _: &'a Path, _: Language) -> Transcription<'a> {
        Box::pin(async { Ok(self.0.clone()) })
    }
}

/// The first row of the text and the one after the last, in each image of a black video.
fn text_rows(export: &Path) -> Vec<Option<(usize, usize)>> {
    let output = Command::new(find_tool("ffmpeg"))
        .args(["-v", "error", "-i"])
        .arg(export)
        .args("-map 0:v -vf format=gray -f rawvideo -".split(' '))
        .output()
        .unwrap();
    assert!(output.status.success());
    let images = output.stdout.chunks(1080 * 1920);
    images
        .map(|image| {
            let inked = |row: &[u8]| row.iter().any(|pixel| *pixel > 128);
            let first = image.chunks(1080).position(inked)?;
            let last = image.chunks(1080).rposition(inked)?;
            Some((first, last + 1))
        })
        .collect()
}

#[tokio::test]
async fn the_subtitles_are_centred_between_the_halves_and_do_not_move_elsewhere() {
    let video = |output| {
        generate(
            "-f lavfi -i color=black:s=640x360:r=30:d=4 -f lavfi -i sine=d=4 \
             -c:v libx264 -pix_fmt yuv420p -c:a aac",
            output,
        )
    };
    // The second person leaves after two seconds.
    let faces = |image: &Image| {
        let mut faces = vec![speaker(0.2, 0.3, image.time, true)];
        if image.time < 2.0 {
            faces.push(face(0.8, 0.3));
        }
        Ok(faces)
    };
    let word = |text: &str, start: f64, end: f64| Word {
        text: text.to_owned(),
        start,
        end,
    };
    // Two lines, then a group that goes on after the split screen, then another one.
    let words = vec![
        word("HHHHH", 0.2, 0.4),
        word("HHHHH", 0.4, 0.6),
        word("HHHHH", 0.6, 0.8),
        word("HHHH", 1.7, 2.4),
        word("HHHH", 3.0, 3.5),
    ];
    let (scene, _) = with_faces(true, video, (0.0, 4.0), faces).await;
    let engine = scene.engine.with_transcriber(FixedWords(words));
    let scene = Scene { engine, ..scene };

    for style in [SubtitleStyle::WordGroups, SubtitleStyle::HighlightedWord] {
        let subtitles = SubtitleSettings {
            enabled: true,
            language: Language::French,
            style,
            ..SubtitleSettings::default()
        };
        let id = &scene.project.id;
        scene.engine.set_subtitles(id, subtitles).unwrap();
        set_split(&scene, &ids(&scene));
        let split = text_rows(&scene.generate(0).await.unwrap().path);
        set_mode(&scene, &ids(&scene), FramingMode::Manual);
        let manual = text_rows(&scene.generate(0).await.unwrap().path);

        // The groups are read at the same times, and have their full size in these images.
        let height = |(top, bottom): (usize, usize)| bottom - top;
        for (image, lines) in [(26, 2), (57, 1), (65, 1)] {
            let (top, bottom) = split[image].unwrap();
            assert!((top + bottom).abs_diff(2 * 960) <= 16, "{top} {bottom}");
            let expected = height(manual[image].unwrap());
            assert!(height((top, bottom)).abs_diff(expected) <= 2);
            assert_eq!(height((top, bottom)) > 120, lines == 2);
        }
        assert_eq!(split[100], manual[100]);
        assert!(split[100].unwrap().0 > 1300);
    }
}

#[tokio::test]
async fn the_preview_shows_the_two_halves_of_each_image_of_the_export() {
    // The second person arrives later, and moves.
    let scene = split(4.0, |image| {
        let mut faces = vec![speaker(0.75, 0.3, image.time, true)];
        if image.time >= 1.5 {
            faces.push(face(0.1 + 0.05 * image.time, 0.3));
        }
        faces
    })
    .await;
    let (id, clip) = (&scene.project.id, &scene.project.clips[0].id);
    scene.engine.analyse_clip(id, clip, |_| {}).await.unwrap();

    let preview = scene.engine.framing_preview(id, clip).unwrap().unwrap();

    let [first, second] = &preview.passages[..] else {
        panic!("{:?}", preview.passages);
    };
    assert_eq!(first.layout, FramingLayout::Full);
    assert_eq!(second.layout, FramingLayout::Split);
    assert!((first.end - 1.5).abs() < 0.04, "{}", first.end);
    let exported = halves(&scene.generate(0).await.unwrap().path);
    assert_passages(&exported, &[(false, 45), (true, 120)], 1);
    let start = first.zones[0].corners.len();
    let [top, bottom] = &second.zones[..] else {
        panic!("{second:?}");
    };
    assert_eq!(start + top.corners.len(), exported.len());
    for (index, halves) in exported[start..].iter().enumerate() {
        for (zone, shown) in [top, bottom].into_iter().zip(halves) {
            let (left, above) = zone.corners[index];
            let expected = [left, left + zone.width, above, above + zone.height];
            let found = [shown.left, shown.right, shown.top, shown.bottom];
            for (found, expected) in found.iter().zip(expected) {
                assert!(
                    (found - expected).abs() < 0.03,
                    "{shown:?} au lieu de {expected:?}"
                );
            }
        }
    }

    // Without the option, the same analysis shows a single zone.
    set_mode(&scene, &ids(&scene), FramingMode::Automatic);
    let preview = scene.engine.framing_preview(id, clip).unwrap().unwrap();
    assert!(
        preview
            .passages
            .iter()
            .all(|passage| passage.zones.len() == 1)
    );
}

#[tokio::test]
async fn a_passage_is_split_by_a_correction_in_a_clip_in_full_screen() {
    // The one on the left never speaks.
    let scene = split(5.0, |image| {
        vec![face(0.2, 0.3), speaker(0.75, 0.3, image.time, true)]
    })
    .await;
    set_mode(&scene, &ids(&scene), FramingMode::Automatic);
    let (id, clip) = (&scene.project.id, &scene.project.clips[0].id);
    let correction = FramingCorrection {
        start: 1.5,
        end: 3.0,
        shown: CorrectedView::Split,
    };
    scene.engine.correct_framing(id, clip, correction).unwrap();

    let halves = halves(&scene.generate(0).await.unwrap().path);

    assert_passages(&halves, &[(false, 45), (true, 90), (false, 150)], 0);
    assert_full(&halves[20], 0.75);
    let [top, bottom] = &halves[60];
    assert!(top.contains(0.2) && !top.contains(0.75), "{top:?}");
    assert!(bottom.contains(0.75) && !bottom.contains(0.2), "{bottom:?}");
    assert_full(&halves[120], 0.75);
}

#[tokio::test]
async fn an_intro_does_not_change_what_comes_after_it() {
    let scene = split(4.0, |image| {
        let mut faces = vec![speaker(0.75, 0.3, image.time, true)];
        if image.time >= 2.0 {
            faces.push(face(0.1 + 0.05 * image.time, 0.3));
        }
        faces
    })
    .await;
    let without = halves(&scene.generate(0).await.unwrap().path);
    let intro = IntroSettings {
        enabled: true,
        seconds: 1,
        ..IntroSettings::default()
    };
    scene.engine.set_intro(&scene.project.id, intro).unwrap();

    let with = halves(&scene.generate(0).await.unwrap().path);

    assert_eq!(with.len(), without.len());
    for (with, without) in with.iter().zip(&without).skip(30) {
        for (with, without) in with.iter().zip(without) {
            assert!(
                (with.left - without.left).abs() < 0.01,
                "{with:?} {without:?}"
            );
            assert!(
                (with.right - without.right).abs() < 0.01,
                "{with:?} {without:?}"
            );
        }
    }
}
