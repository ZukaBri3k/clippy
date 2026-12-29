//! Tests du mode gaming, écrits à travers la façade du moteur, avec le vrai FFmpeg et des
//! visages simulés. Dans le jeu, la luminosité indique la position horizontale et une couleur la
//! position verticale. La webcam inverse la luminosité et a une autre teinte : on sait donc
//! quelle zone montre chaque partie, et si elle déborde sur l'autre.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use clippy_lib::engine::{
    CorrectedView, Face, FramingCorrection, FramingLayout, FramingPassage, FramingPreview,
    GamingSettings, GamingZone, Image, IntroSettings, Language, SubtitleSettings, Transcriber,
    Transcription, Word,
};
use common::faces::{RAMP, data_dir, face, speaker, with_faces};
use common::{Scene, find_tool, generate, ids, open_engine};

/// The left, right, top and bottom sides of the webcam, in fractions of the image.
const WEBCAM: [f64; 4] = [0.025, 0.25, 0.05, 0.45];

/// 640 × 360, with a webcam and without any sound.
fn generate_game([left, right, top, bottom]: [f64; 4], seconds: f64, output: PathBuf) -> PathBuf {
    let inside = format!("gte(X/W\\,{left})*lt(X/W\\,{right})*gte(Y/H\\,{top})*lt(Y/H\\,{bottom})");
    generate(
        &format!(
            "-f lavfi -i color=s=640x360:r=25:d={seconds} -vf format=yuv444p,geq=\
             lum=if({inside}\\,235-219*X/W\\,16+219*X/W):cb=16+224*Y/H:cr=if({inside}\\,200\\,128) \
             -c:v libx264 -preset ultrafast -crf 10 -pix_fmt yuv420p"
        ),
        output,
    )
}

/// Same, then without the webcam or with a zoom after `cut` seconds. `end` is the filter of the
/// second part.
fn generate_two_parts(cut: f64, seconds: f64, end: &str, output: PathBuf) -> PathBuf {
    let whole = generate_game(WEBCAM, seconds, output.with_extension("whole.mp4"));
    generate(
        &format!(
            "-i {} -filter_complex [0]split[a][b];[a]trim=end={cut}[c];\
             [b]trim=start={cut},setpts=PTS-STARTPTS,{end}[d];[c][d]concat \
             -c:v libx264 -preset ultrafast -crf 10 -pix_fmt yuv420p",
            whole.display()
        ),
        output,
    )
}

/// The face of the player, in the middle of a webcam.
fn player([left, right, top, bottom]: [f64; 4]) -> Face {
    let height = 0.4 * (bottom - top);
    let width = height * 9.0 / 16.0;
    Face {
        left: (left + right - width) / 2.0,
        top: (top + bottom - height) / 2.0,
        width,
        height,
        mouth: Some(0.1),
    }
}

/// What a part of the export shows of the source.
#[derive(Debug, Clone, Copy)]
struct Shown {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    /// Only the webcam, only the game, or `None` when both are seen.
    webcam: Option<bool>,
}

impl Shown {
    fn middle(&self) -> f64 {
        (self.left + self.right) / 2.0
    }
}

/// The top 40 % of each image of an export, then the rest.
fn parts(export: &Path) -> Vec<[Shown; 2]> {
    const COLUMNS: usize = 20;
    const ROWS: usize = 50;
    let output = Command::new(find_tool("ffmpeg"))
        .args(["-v", "error", "-i"])
        .arg(export)
        .args(["-vf", "scale=20:50:flags=area,format=yuv444p"])
        .args(["-f", "rawvideo", "-"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let plane = COLUMNS * ROWS;
    let images = output.stdout.chunks(3 * plane);
    let part = |image: &[u8], first: usize, last: usize| {
        let cell = |index: usize, row: usize, column: usize| {
            f64::from(image[index * plane + row * COLUMNS + column])
        };
        // The cells on the edges touch the other part.
        let hues = (first + 1..last - 1).flat_map(|row| (1..COLUMNS - 1).map(move |x| (row, x)));
        let hues: Vec<f64> = hues.map(|(row, column)| cell(2, row, column)).collect();
        let webcam = if hues.iter().all(|hue| (hue - 200.0).abs() < 8.0) {
            Some(true)
        } else if hues.iter().all(|hue| (hue - 128.0).abs() < 8.0) {
            Some(false)
        } else {
            None
        };
        let row = (first + last) / 2;
        let across = |column: usize| {
            let place = (cell(0, row, column) - 16.0) / 219.0;
            if webcam == Some(true) {
                1.0 - place
            } else {
                place
            }
        };
        let down = |row: usize| (cell(1, row, COLUMNS / 2) - 16.0) / 224.0;
        // From the middle of two cells to the edges.
        let edges = |a: f64, b: f64, cells: usize| {
            let margin = 2.5 * (b - a) / (cells - 5) as f64;
            (a - margin, b + margin)
        };
        let (left, right) = edges(across(2), across(COLUMNS - 3), COLUMNS);
        let (top, bottom) = edges(down(first + 2), down(last - 3), last - first);
        Shown {
            left,
            right,
            top,
            bottom,
            webcam,
        }
    };
    images
        .map(|image| [part(image, 0, 20), part(image, 20, ROWS)])
        .collect()
}

/// An automatic clip that lasts as long as its source.
async fn game(webcam: [f64; 4], seconds: f64) -> Scene {
    let video = move |output| generate_game(webcam, seconds, output);
    let faces = move |_: &Image| Ok(vec![player(webcam)]);
    with_faces(false, video, (0.0, seconds), faces).await.0
}

/// Checks that an image shows this webcam above the game.
#[track_caller]
fn assert_gaming([webcam, game]: &[Shown; 2], [left, right, top, bottom]: [f64; 4]) {
    const TOLERANCE: f64 = 0.012;
    assert_eq!(webcam.webcam, Some(true), "{webcam:?}");
    assert!(
        webcam.left > left - TOLERANCE && webcam.right < right + TOLERANCE,
        "{webcam:?}"
    );
    assert!(
        webcam.top > top - TOLERANCE && webcam.bottom < bottom + TOLERANCE,
        "{webcam:?}"
    );
    // 1080 × 768 above 1080 × 1152: nothing is stretched.
    let ratio =
        |shown: &Shown| (shown.right - shown.left) * 640.0 / ((shown.bottom - shown.top) * 360.0);
    assert!((ratio(webcam) - 1080.0 / 768.0).abs() < 0.1, "{webcam:?}");
    assert_eq!(game.webcam, Some(false), "{game:?}");
    assert!((ratio(game) - 1080.0 / 1152.0).abs() < 0.05, "{game:?}");
}

#[tokio::test]
async fn a_player_is_shown_above_the_game() {
    let scene = game(WEBCAM, 2.0).await;

    let parts = parts(&scene.generate(0).await.unwrap().path);

    assert_eq!(parts.len(), 60);
    for image in &parts {
        assert_gaming(image, WEBCAM);
        let [webcam, game] = image;
        // As large as possible.
        assert!(webcam.right - webcam.left > 0.2, "{webcam:?}");
        assert!(game.bottom - game.top > 0.96, "{game:?}");
        // As close to the middle of the image as the webcam lets it.
        assert!((game.middle() - 0.53).abs() < 0.03, "{game:?}");
    }
}

fn choose(scene: &Scene, gaming: GamingSettings) {
    let id = &scene.project.id;
    scene.engine.set_gaming(id, &ids(scene), gaming).unwrap();
}

async fn preview(scene: &Scene) -> FramingPreview {
    let (id, clip) = (&scene.project.id, &scene.project.clips[0].id);
    scene.engine.analyse_clip(id, clip, |_| {}).await.unwrap();
    scene.engine.framing_preview(id, clip).unwrap().unwrap()
}

#[tokio::test]
async fn the_webcam_is_found_in_any_corner_and_away_from_the_sides() {
    let places = [
        [0.0, 0.25, 0.0, 0.4],
        [0.75, 1.0, 0.0, 0.4],
        [0.78, 0.98, 0.55, 0.95],
        [0.0, 0.22, 0.6, 1.0],
        [0.0, 0.2, 0.3, 0.7],
    ];
    for webcam in places {
        let scene = game(webcam, 1.0).await;
        for image in &parts(&scene.generate(0).await.unwrap().path) {
            assert_gaming(image, webcam);
        }
    }
}

#[tokio::test]
async fn a_small_face_without_any_webcam_is_not_a_game() {
    let video = |output| {
        generate(
            &format!(
                "-f lavfi -i color=s=640x360:r=25:d=1 -vf {RAMP} \
                 -c:v libx264 -preset ultrafast -pix_fmt yuv420p"
            ),
            output,
        )
    };
    let faces = |_: &Image| Ok(vec![player(WEBCAM)]);
    let (scene, _) = with_faces(false, video, (0.0, 1.0), faces).await;

    let preview = preview(&scene).await;

    assert!(!preview.gaming);
    assert_eq!(preview.passages[0].layout, FramingLayout::Full);
    assert!(preview.webcams.iter().all(Option::is_none));
}

#[tokio::test]
async fn a_scenery_whose_lines_go_on_beyond_the_face_is_not_a_webcam() {
    // A window frame: two bars that cross the whole image.
    let video = |output| {
        generate(
            "-f lavfi -i color=gray:s=640x360:r=25:d=1 -vf \
             drawbox=x=160:w=8:h=360:color=white:t=fill,drawbox=y=170:w=640:h=8:color=white:t=fill \
             -c:v libx264 -preset ultrafast -pix_fmt yuv420p",
            output,
        )
    };
    let faces = |_: &Image| Ok(vec![player(WEBCAM)]);
    let (scene, _) = with_faces(false, video, (0.0, 1.0), faces).await;
    assert!(!preview(&scene).await.gaming);
}

#[tokio::test]
async fn the_user_can_refuse_the_game_that_was_found() {
    let scene = game(WEBCAM, 1.0).await;
    assert!(preview(&scene).await.gaming);

    choose(
        &scene,
        GamingSettings {
            enabled: Some(false),
            ..GamingSettings::default()
        },
    );

    let preview = preview(&scene).await;
    assert!(!preview.gaming);
    // The webcam is still known, if the user changes their mind.
    assert!(preview.webcams.iter().all(Option::is_some));
    let layouts = preview.passages.iter().map(|passage| passage.layout);
    assert_eq!(layouts.collect::<Vec<_>>(), [FramingLayout::Full]);
    // The choice is saved with the project.
    let project = open_engine(&data_dir(&scene)).last_project().unwrap();
    let gaming = &project.unwrap().clips[0].framing.gaming;
    assert_eq!(gaming.enabled, Some(false));
}

#[tokio::test]
async fn the_user_can_ask_for_a_game_when_no_webcam_is_found() {
    let forced = GamingSettings {
        enabled: Some(true),
        ..GamingSettings::default()
    };
    // A character of the game is larger than the player, who has no frame around.
    for with_faces_found in [true, false] {
        let video = |output| {
            generate(
                &format!(
                    "-f lavfi -i color=s=640x360:r=25:d=1 -vf {RAMP} \
                     -c:v libx264 -preset ultrafast -pix_fmt yuv420p"
                ),
                output,
            )
        };
        let faces = move |_: &Image| {
            Ok(if with_faces_found {
                vec![face(0.5, 0.3), face(0.85, 0.12)]
            } else {
                vec![]
            })
        };
        let (scene, _) = with_faces(false, video, (0.0, 1.0), faces).await;
        choose(&scene, forced.clone());

        let preview = preview(&scene).await;

        assert!(preview.gaming);
        let [passage] = &preview.passages[..] else {
            panic!("{:?}", preview.passages);
        };
        assert_eq!(passage.layout, FramingLayout::Gaming);
        let zone = &passage.zones[0];
        let (left, _) = zone.corners[0];
        if with_faces_found {
            assert!((left + zone.width / 2.0 - 0.85).abs() < 0.02, "{zone:?}");
        } else {
            assert_eq!(zone.corners[0], (0.0, 0.0));
        }
        scene.generate(0).await.unwrap();
    }
}

#[tokio::test]
async fn the_zones_chosen_by_the_user_are_shown() {
    let scene = game(WEBCAM, 1.0).await;
    let zone = |left: f64, top: f64, height: f64| GamingZone {
        left,
        top,
        height,
        around: Some([0.025, 0.05, 0.225, 0.4]),
    };
    choose(
        &scene,
        GamingSettings {
            enabled: None,
            webcam: Some(zone(0.05, 0.1, 0.2)),
            game: Some(zone(0.6, 0.3, 0.5)),
        },
    );

    for [webcam, game] in parts(&scene.generate(0).await.unwrap().path) {
        let close = |a: f64, b: f64| (a - b).abs() < 0.015;
        assert_eq!(webcam.webcam, Some(true));
        assert!(
            close(webcam.left, 0.05) && close(webcam.top, 0.1),
            "{webcam:?}"
        );
        assert!(close(webcam.bottom, 0.3), "{webcam:?}");
        assert!(close(game.left, 0.6) && close(game.top, 0.3), "{game:?}");
        assert!(close(game.bottom, 0.8), "{game:?}");
    }
}

#[tokio::test]
async fn zones_that_mean_nothing_do_not_prevent_the_export() {
    let scene = game(WEBCAM, 1.0).await;
    let numbers = [f64::NAN, f64::INFINITY, -5.0, 0.0, 1.0, 1e300];
    for number in numbers {
        let zone = Some(GamingZone {
            left: number,
            top: number,
            height: number,
            around: Some([number; 4]),
        });
        choose(
            &scene,
            GamingSettings {
                enabled: Some(true),
                webcam: zone,
                game: zone,
            },
        );
        for passage in preview(&scene).await.passages {
            for zone in &passage.zones {
                for (left, top) in &zone.corners {
                    let inside = *left >= 0.0 && *top >= 0.0;
                    let (right, bottom) = (left + zone.width, top + zone.height);
                    assert!(
                        inside && right < 1.0001 && bottom < 1.0001,
                        "{number} {zone:?}"
                    );
                }
            }
        }
        scene.generate(0).await.unwrap();
    }
}

#[tokio::test]
async fn the_webcam_is_followed_when_the_whole_image_is_zoomed() {
    // One and a quarter time larger, from the top left corner. The faces do not say it.
    let zoom = "scale=800:450,crop=640:360:0:0";
    let zoomed = WEBCAM.map(|side| side * 1.25);
    let video = move |output| generate_two_parts(1.6, 3.2, zoom, output);
    let faces =
        move |image: &Image| Ok(vec![player(if image.time < 1.6 { WEBCAM } else { zoomed })]);
    let (scene, _) = with_faces(false, video, (0.0, 3.2), faces).await;

    let parts = parts(&scene.generate(0).await.unwrap().path);

    assert_eq!(parts.len(), 96);
    for (index, [webcam, game]) in parts.iter().enumerate() {
        // The images that touch the zoom are between two places.
        if !(44..52).contains(&index) {
            assert_eq!(webcam.webcam, Some(true), "{index} {webcam:?}");
            assert_eq!(game.webcam, Some(false), "{index} {game:?}");
        }
    }
}

#[tokio::test]
async fn the_parts_of_a_game_without_the_webcam_are_in_full_screen() {
    // The webcam goes away: only the game is left, reversed.
    let end = "crop=320:180:320:180,scale=640:360";
    let video = move |output| generate_two_parts(3.0, 5.0, end, output);
    let faces = |image: &Image| {
        Ok(if image.time < 3.0 {
            vec![player(WEBCAM)]
        } else {
            vec![]
        })
    };
    let (scene, _) = with_faces(false, video, (0.0, 5.0), faces).await;

    let preview = preview(&scene).await;

    assert!(preview.gaming);
    let layouts = preview.passages.iter();
    let layouts: Vec<_> = layouts.map(|passage| passage.layout).collect();
    assert_eq!(layouts, [FramingLayout::Gaming, FramingLayout::WithoutFace]);
    assert!((preview.passages[0].end - 3.0).abs() < 0.05);
}

#[tokio::test]
async fn the_player_alone_in_the_whole_image_is_not_cut_in_two() {
    // The editor shows the player in full screen. The shelves behind have the sides of the webcam.
    let end = "drawbox=x=0:y=0:w=640:h=360:color=gray:t=fill,\
               drawbox=x=16:y=18:w=144:h=144:color=white:t=fill";
    let video = move |output| generate_two_parts(3.0, 5.0, end, output);
    let faces = |image: &Image| {
        Ok(vec![if image.time < 3.0 {
            player(WEBCAM)
        } else {
            face(0.6, 0.38)
        }])
    };
    let (scene, _) = with_faces(false, video, (0.0, 5.0), faces).await;

    let preview = preview(&scene).await;

    let layouts = preview.passages.iter();
    let layouts: Vec<_> = layouts.map(|passage| passage.layout).collect();
    assert_eq!(layouts, [FramingLayout::Gaming, FramingLayout::Full]);
}

#[tokio::test]
async fn the_preview_shows_the_zones_of_the_export() {
    let scene = game(WEBCAM, 1.0).await;
    let preview = preview(&scene).await;
    let exported = parts(&scene.generate(0).await.unwrap().path);

    assert_eq!(preview.webcams.len(), exported.len());
    let [passage] = &preview.passages[..] else {
        panic!("{:?}", preview.passages);
    };
    for (index, image) in exported.iter().enumerate() {
        for (zone, shown) in passage.zones.iter().zip(image) {
            let (left, top) = zone.corners[index];
            let expected = [left, left + zone.width, top, top + zone.height];
            let found = [shown.left, shown.right, shown.top, shown.bottom];
            for (found, expected) in found.iter().zip(expected) {
                assert!((found - expected).abs() < 0.02, "{shown:?} {expected:?}");
            }
        }
    }
}

#[tokio::test]
async fn a_passage_of_a_game_can_be_corrected() {
    let scene = game(WEBCAM, 4.0).await;
    let (id, clip) = (&scene.project.id, &scene.project.clips[0].id);
    let correction = FramingCorrection {
        start: 1.5,
        end: 3.0,
        shown: CorrectedView::Position { position: 0.5 },
    };
    scene.engine.correct_framing(id, clip, correction).unwrap();

    let parts = parts(&scene.generate(0).await.unwrap().path);

    for (index, image) in parts.iter().enumerate() {
        if (45..90).contains(&index) {
            assert!((image[1].middle() - 0.5).abs() < 0.02, "{index} {image:?}");
            assert_eq!(image[0].webcam, Some(false), "{index} {image:?}");
        } else {
            assert_gaming(image, WEBCAM);
        }
    }
}

struct FixedWords;

impl Transcriber for FixedWords {
    fn transcribe<'a>(&'a self, _: &'a Path, _: Language) -> Transcription<'a> {
        let word = |start: f64| Word {
            text: "HHHHH".to_owned(),
            start,
            end: start + 0.4,
        };
        Box::pin(async move { Ok(vec![word(0.2), word(1.7)]) })
    }
}

#[tokio::test]
async fn the_intro_comes_first_and_the_subtitles_are_between_the_player_and_the_game() {
    // Black, with a webcam whose frame is just bright enough to be found.
    let video = |output| {
        generate(
            "-f lavfi -i color=black:s=640x360:r=25:d=3 -f lavfi -i sine=d=3 \
             -vf drawbox=x=16:y=18:w=144:h=144:color=0x303030:t=fill \
             -c:v libx264 -pix_fmt yuv420p -c:a aac",
            output,
        )
    };
    let faces = |image: &Image| {
        let player = player(WEBCAM);
        let mouth = speaker(0.5, 0.3, image.time, true).mouth;
        Ok(vec![Face { mouth, ..player }])
    };
    let (scene, _) = with_faces(false, video, (0.0, 3.0), faces).await;
    let engine = scene.engine.with_transcriber(FixedWords);
    let scene = Scene { engine, ..scene };
    let id = &scene.project.id;
    let subtitles = SubtitleSettings {
        enabled: true,
        ..SubtitleSettings::default()
    };
    scene.engine.set_subtitles(id, subtitles).unwrap();
    let intro = IntroSettings {
        enabled: true,
        seconds: 1,
        ..IntroSettings::default()
    };
    scene.engine.set_intro(id, intro).unwrap();

    let export = scene.generate(0).await.unwrap().path;

    let output = Command::new(find_tool("ffmpeg"))
        .args(["-v", "error", "-i"])
        .arg(&export)
        .args("-map 0:v -vf format=gray -f rawvideo -".split(' '))
        .output()
        .unwrap();
    let images: Vec<&[u8]> = output.stdout.chunks(1080 * 1920).collect();
    assert_eq!(images.len(), 90);
    let text = |image: &[u8]| {
        let inked = |row: &[u8]| row.iter().any(|pixel| *pixel > 150);
        let first = image.chunks(1080).position(inked)?;
        Some((first, image.chunks(1080).rposition(inked)?))
    };
    // During the intro, the whole image is shown under its title: the subtitles are elsewhere.
    let grey = |image: &[u8], row: usize| image[row * 1080 + 40];
    assert!(grey(images[80], 40) > 40 && grey(images[80], 1200) < 30);
    assert!(grey(images[5], 1200) < 40);
    let (top, bottom) = text(images[58]).unwrap();
    assert!((top + bottom).abs_diff(2 * 768) <= 16, "{top} {bottom}");
}

#[tokio::test]
async fn nothing_changes_when_a_clip_does_not_exist() {
    let scene = game(WEBCAM, 1.0).await;
    let with_unknown = [ids(&scene)[0].clone(), "unknown".to_owned()];
    let gaming = GamingSettings {
        enabled: Some(true),
        ..GamingSettings::default()
    };
    let id = &scene.project.id;
    assert!(scene.engine.set_gaming(id, &with_unknown, gaming).is_err());
    let project = scene.engine.open_project(id).unwrap();
    assert_eq!(project.clips[0].framing.gaming, GamingSettings::default());
}

#[tokio::test]
async fn the_game_can_last_longer_or_less_than_the_webcam() {
    // The webcam goes away while the rest of the image stays the same.
    let video = |output: PathBuf| {
        let webcam = generate_game(WEBCAM, 4.0, output.with_extension("webcam.mp4"));
        generate(
            &format!(
                "-i {} -vf format=yuv444p,geq=lum=if(lt(T\\,2.4)\\,lum(X\\,Y)\\,16+219*X/W):\
                 cb=cb(X\\,Y):cr=if(lt(T\\,2.4)\\,cr(X\\,Y)\\,128) \
                 -c:v libx264 -preset ultrafast -crf 10 -pix_fmt yuv420p",
                webcam.display()
            ),
            output,
        )
    };
    let faces = |image: &Image| {
        Ok(vec![if image.time < 2.39 {
            player(WEBCAM)
        } else {
            face(0.7, 0.3)
        }])
    };
    let (scene, _) = with_faces(false, video, (0.0, 4.0), faces).await;
    let before = preview(&scene).await.passages;
    let layouts = |passages: &[FramingPassage]| -> Vec<(FramingLayout, usize)> {
        let passages = passages.iter();
        passages
            .map(|passage| (passage.layout, passage.zones[0].corners.len()))
            .collect()
    };
    let (game, full) = (FramingLayout::Gaming, FramingLayout::Full);
    let found = layouts(&before);
    assert_eq!((found.len(), found[0].0, found[1].0), (2, game, full));
    let move_change = |from, to| {
        let (id, clip) = (&scene.project.id, &scene.project.clips[0].id);
        let engine = &scene.engine;
        engine.move_framing_change(id, clip, from, to).unwrap();
        let preview = engine.framing_preview(id, clip).unwrap();
        preview.unwrap().passages
    };

    let longer = move_change(before[1].start, 2.8);
    assert_eq!(layouts(&longer), [(game, 84), (full, 36)]);
    scene.generate(0).await.unwrap();

    let shorter = move_change(2.8, 1.2);
    assert_eq!(layouts(&shorter), [(game, 36), (full, 84)]);
}

#[tokio::test]
async fn a_single_passage_can_show_the_player_above_the_game() {
    // The rest of the clip does not, whatever the reason is.
    let scene = game(WEBCAM, 4.0).await;
    choose(
        &scene,
        GamingSettings {
            enabled: Some(false),
            ..GamingSettings::default()
        },
    );
    let (id, clip) = (&scene.project.id, &scene.project.clips[0].id);
    let before = preview(&scene).await.passages;
    let correction = FramingCorrection {
        start: 1.5,
        end: 3.0,
        shown: CorrectedView::Gaming,
    };
    scene.engine.correct_framing(id, clip, correction).unwrap();

    let passages = preview(&scene).await.passages;
    let layouts: Vec<_> = passages.iter().map(|passage| passage.layout).collect();
    let (gaming, full) = (FramingLayout::Gaming, FramingLayout::Full);
    assert_eq!(layouts, [full, gaming, full]);
    let parts = parts(&scene.generate(0).await.unwrap().path);
    for image in &parts[45..90] {
        assert_gaming(image, WEBCAM);
    }

    scene.engine.reset_framing(id, clip, 1.5).unwrap();
    let after = preview(&scene).await.passages;
    let layouts: Vec<_> = after.iter().map(|passage| passage.layout).collect();
    assert_eq!(layouts, [full; 3]);
    let shown = |passages: &[FramingPassage]| -> Vec<(f64, f64)> {
        let corners = passages.iter().map(|passage| &passage.zones[0].corners);
        corners.flatten().copied().collect()
    };
    assert_eq!(shown(&after), shown(&before));
}

#[tokio::test]
async fn a_passage_without_any_webcam_can_still_show_the_game() {
    let scene = game([0.0, 0.0, 0.0, 0.0], 2.0).await;
    let (id, clip) = (&scene.project.id, &scene.project.clips[0].id);
    let correction = FramingCorrection {
        start: 0.0,
        end: 1.0,
        shown: CorrectedView::Gaming,
    };
    scene.engine.correct_framing(id, clip, correction).unwrap();
    let preview = preview(&scene).await;
    assert!(!preview.gaming);
    assert_eq!(preview.passages[0].layout, FramingLayout::Gaming);
    assert!(preview.passages[0].corrected);
    scene.generate(0).await.unwrap();
}
