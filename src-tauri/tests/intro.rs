//! Tests de l'intro avec le titre du clip, des polices et des couleurs, écrits à travers la
//! façade du moteur.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use clippy_lib::engine::{
    Color, Engine, FontChoice, GenerationError, IntroSettings, Language, ProjectError, SearchPaths,
    SubtitleSettings, SubtitleStyle, Transcriber, Transcription, Word,
};
use common::{Scene, create_project, find_tool, generate, open_engine, set_position};
use tempfile::TempDir;

const SYSTEM_FONTS: &str = "/System/Library/Fonts/Supplemental";
const SIZE: usize = 1080 * 1920 * 3;

/// Four seconds in 16:9: red on the left, green in the middle, blue on the right.
fn three_colors(output: PathBuf) -> PathBuf {
    generate(
        "-f lavfi -i color=red:s=640x360:r=30:d=4 -f lavfi -i sine=d=4 \
         -vf drawbox=x=213:w=214:c=lime:t=fill,drawbox=x=427:w=213:c=blue:t=fill \
         -c:v libx264 -pix_fmt yuv420p -c:a aac",
        output,
    )
}

fn black(output: PathBuf) -> PathBuf {
    generate(
        "-f lavfi -i color=black:s=640x360:r=30:d=4 -f lavfi -i sine=d=4 \
         -c:v libx264 -pix_fmt yuv420p -c:a aac",
        output,
    )
}

fn intro(seconds: u32) -> IntroSettings {
    IntroSettings {
        enabled: true,
        seconds,
        // Not one of the colours of the video.
        color: Color::new(0xff, 0x00, 0xff),
        ..IntroSettings::default()
    }
}

/// These images of the export, in RGB.
fn images(export: &Path, indexes: &[usize]) -> Vec<Vec<u8>> {
    let selected: Vec<String> = indexes.iter().map(|i| format!("eq(n,{i})")).collect();
    let output = Command::new(find_tool("ffmpeg"))
        .args(["-v", "error", "-i"])
        .arg(export)
        .args(["-map", "0:v", "-fps_mode", "passthrough", "-vf"])
        .arg(format!("select='{}',format=rgb24", selected.join("+")))
        .args(["-f", "rawvideo", "-"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let images: Vec<Vec<u8>> = output.stdout.chunks(SIZE).map(<[u8]>::to_vec).collect();
    assert_eq!(images.len(), indexes.len());
    images
}

fn is_close(pixel: &[u8], color: [u8; 3]) -> bool {
    pixel.iter().zip(color).all(|(a, b)| a.abs_diff(b) < 50)
}

/// The left, right, top and bottom limits of the pixels of this colour.
fn limits(image: &[u8], color: [u8; 3]) -> Option<[usize; 4]> {
    let pixels = image.chunks(3).enumerate();
    let found = pixels.filter(|(_, pixel)| is_close(pixel, color));
    found.fold(None, |limits, (index, _)| {
        let (x, y) = (index % 1080, index / 1080);
        let [left, right, top, bottom] = limits.unwrap_or([x, x, y, y]);
        Some([left.min(x), right.max(x), top.min(y), bottom.max(y)])
    })
}

fn at(image: &[u8], x: usize, y: usize) -> &[u8] {
    &image[(y * 1080 + x) * 3..][..3]
}

const LABEL: [u8; 3] = [255, 0, 255];

fn has_label(image: &[u8]) -> bool {
    limits(image, LABEL).is_some()
}

#[tokio::test]
async fn the_intro_is_off_at_first_and_the_choice_is_kept_with_the_project() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let id = create_project(&engine, dir.path()).await;
    let created = engine.last_project().unwrap().unwrap();
    assert!(!created.render_settings.intro.enabled);

    let project = engine.set_intro(&id, intro(5)).unwrap();

    assert_eq!(project.render_settings.intro, intro(5));
    assert_eq!(open_engine(&app_data).last_project(), Ok(Some(project)));
}

/// Projects created before the intro, the fonts and the colours have none.
#[tokio::test]
async fn an_older_project_keeps_the_look_it_had() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let id = create_project(&engine, dir.path()).await;
    let file = app_data.join("projects").join(format!("{id}.json"));
    let mut saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let settings = saved["project"]["renderSettings"].as_object_mut().unwrap();
    settings.remove("intro").unwrap();
    let subtitles = settings["subtitles"].as_object_mut().unwrap();
    assert_eq!(subtitles.remove("font"), Some("montserrat".into()));
    assert_eq!(subtitles.remove("highlightColor"), Some("#ffd700".into()));
    std::fs::write(&file, saved.to_string()).unwrap();

    let project = open_engine(&app_data).last_project().unwrap().unwrap();

    assert_eq!(project.render_settings.intro, IntroSettings::default());
    let subtitles = project.render_settings.subtitles;
    assert_eq!(subtitles, SubtitleSettings::default());
}

#[tokio::test]
async fn the_whole_image_is_shown_under_the_title_then_the_chosen_framing() {
    let scene = Scene::new(three_colors, 0.0, 3.0).await;
    set_position(&scene, 0, 1.0);
    let id = &scene.project.id;
    scene.engine.set_intro(id, intro(2)).unwrap();

    let export = scene.generate(0).await.unwrap().path;

    let images = images(&export, &[0, 59, 60, 89]);
    for image in &images[..2] {
        // From 656 to 1264: the whole width of the source.
        for y in [670, 1250] {
            assert!(is_close(at(image, 20, y), [255, 0, 0]));
            assert!(is_close(at(image, 540, y), [0, 255, 0]));
            assert!(is_close(at(image, 1060, y), [0, 0, 255]));
        }
        // Darker around it.
        let around = at(image, 540, 1800);
        assert!(around[1] < 230 && around[1] > 100, "{around:?}");
        let [left, right, top, bottom] = limits(image, LABEL).unwrap();
        assert!((left + right).abs_diff(1080) <= 8, "{left} {right}");
        assert!(top > 200 && bottom < 640, "{top} {bottom}");
    }
    for image in &images[2..] {
        assert_eq!(limits(image, LABEL), None);
        for y in [20, 960, 1900] {
            assert!(is_close(at(image, 540, y), [0, 0, 255]));
        }
    }
}

#[tokio::test]
async fn a_clip_shorter_than_the_intro_and_a_vertical_video_have_their_title() {
    let vertical = |output| {
        generate(
            "-f lavfi -i color=lime:s=360x640:r=30:d=2 -c:v libx264 -pix_fmt yuv420p",
            output,
        )
    };
    let scene = Scene::new(vertical, 0.0, 1.0).await;
    let id = &scene.project.id;
    scene.engine.set_intro(id, intro(3)).unwrap();

    let export = scene.generate(0).await.unwrap().path;

    for image in images(&export, &[0, 29]) {
        assert!(limits(&image, LABEL).is_some());
        // It fills the image: there is nothing blurred, nor darkened.
        for y in [20, 1900] {
            assert!(is_close(at(&image, 540, y), [0, 255, 0]));
        }
    }
}

#[tokio::test]
async fn any_title_stays_within_the_image() {
    let scene = Scene::new(black, 0.0, 0.2).await;
    let id = &scene.project.id;
    scene.engine.set_intro(id, intro(1)).unwrap();
    let clip = &scene.project.clips[0].id;
    let titles = [
        "Le « but » : 100 % fou ! {\\b1} \\N".to_owned(),
        "Anticonstitutionnellement".repeat(4),
        "Un titre vraiment beaucoup trop long ".repeat(8),
        "🔥".to_owned(),
    ];
    for title in titles {
        let draft = common::draft(&title, 0.0, 0.2);
        scene.engine.update_clip(id, clip, draft).unwrap();

        let export = scene.generate(0).await.unwrap().path;

        let image = &images(&export, &[2])[0];
        let [left, right, top, bottom] = limits(image, LABEL).unwrap();
        assert!(left > 20 && right < 1060, "{title} : {left} {right}");
        assert!(top > 180 && bottom < 656, "{title} : {top} {bottom}");
        // The text, whose white is also the one of the border, is inside.
        let [left, right, ..] = limits(image, [255, 255, 255]).unwrap();
        assert!(left > 10 && right < 1070, "{title} : {left} {right}");
    }
}

struct FixedWords(Vec<Word>);

impl Transcriber for FixedWords {
    fn transcribe<'a>(&'a self, _: &'a Path, _: Language) -> Transcription<'a> {
        Box::pin(async { Ok(self.0.clone()) })
    }
}

/// A black video where the same word is said twice, highlighted.
async fn spoken() -> (Scene, SubtitleSettings) {
    let word = |start| Word {
        text: "HHHHHH".to_owned(),
        start,
        end: start + 0.4,
    };
    let scene = Scene::new(black, 0.0, 3.0).await;
    let engine = scene
        .engine
        .with_transcriber(FixedWords(vec![word(0.2), word(2.0)]));
    let settings = SubtitleSettings {
        enabled: true,
        style: SubtitleStyle::HighlightedWord,
        highlight_color: Color::new(0x00, 0xff, 0x00),
        ..SubtitleSettings::default()
    };
    engine
        .set_subtitles(&scene.project.id, settings.clone())
        .unwrap();
    (Scene { engine, ..scene }, settings)
}

const HIGHLIGHT: [u8; 3] = [0, 255, 0];

#[tokio::test]
async fn the_subtitles_have_the_chosen_color_and_stand_on_the_image_during_the_intro() {
    let (scene, _) = spoken().await;
    scene.engine.set_intro(&scene.project.id, intro(1)).unwrap();

    let export = scene.generate(0).await.unwrap().path;

    let images = images(&export, &[15, 68]);
    let [.., top, bottom] = limits(&images[0], HIGHLIGHT).unwrap();
    assert!(top > 1100 && bottom < 1264, "{top} {bottom}");
    let [.., top, bottom] = limits(&images[1], HIGHLIGHT).unwrap();
    assert!(top > 1400 && bottom < 1536, "{top} {bottom}");
}

#[tokio::test]
async fn the_subtitles_are_drawn_with_the_chosen_font() {
    let (scene, settings) = spoken().await;
    let mut widths = Vec::new();
    let import = |file: &str| {
        scene
            .engine
            .import_font(&Path::new(SYSTEM_FONTS).join(file))
    };
    let fonts = [
        "montserrat".to_owned(),
        "impact".to_owned(),
        // Its regular font has the same family name.
        import("Georgia Bold.ttf").unwrap().id,
        // The other kind of outlines, which is found by another name than the one shown.
        import("STIXTwoMath.otf").unwrap().id,
    ];
    for font in fonts {
        let settings = SubtitleSettings {
            font,
            ..settings.clone()
        };
        let id = &scene.project.id;
        scene.engine.set_subtitles(id, settings).unwrap();
        let export = scene.generate(0).await.unwrap().path;
        let [left, right, ..] = limits(&images(&export, &[68])[0], HIGHLIGHT).unwrap();
        widths.push(right - left);
    }

    // Six times the advance of `H`, without its sides: read in each font.
    let advances = [
        (Path::new("fonts").join("Montserrat-ExtraBold.ttf")),
        Path::new(SYSTEM_FONTS).join("Impact.ttf"),
        Path::new(SYSTEM_FONTS).join("Georgia Bold.ttf"),
        Path::new(SYSTEM_FONTS).join("STIXTwoMath.otf"),
    ]
    .map(|path| {
        let bytes = std::fs::read(path).unwrap();
        let face = ttf_parser::Face::parse(&bytes, 0).unwrap();
        let advance = face.glyph_hor_advance(face.glyph_index('H').unwrap());
        6.0 * 84.0 * f64::from(advance.unwrap()) / f64::from(face.units_per_em())
    });
    for (width, advance) in widths.iter().zip(advances) {
        let difference = advance - *width as f64;
        assert!((0.0..25.0).contains(&difference), "{widths:?} {advances:?}");
    }
}

#[tokio::test]
async fn an_imported_font_stays_in_the_list_for_every_project() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let first = engine.fonts();
    assert_eq!(first[0].name, "Montserrat ExtraBold");
    assert!(first.len() > 3 && first.iter().all(|font| !font.imported));
    let file = dir.path().join("ma police.ttf");
    std::fs::copy(Path::new(SYSTEM_FONTS).join("Georgia Bold.ttf"), &file).unwrap();

    let imported = engine.import_font(&file).unwrap();

    assert_eq!((&*imported.name, imported.imported), ("Georgia Bold", true));
    // Importing it again does not add another one.
    assert_eq!(engine.import_font(&file), Ok(imported.clone()));
    std::fs::remove_file(&file).unwrap();
    let expected: Vec<FontChoice> = first.into_iter().chain([imported]).collect();
    assert_eq!(open_engine(&app_data).fonts(), expected);
}

#[tokio::test]
async fn a_file_that_cannot_be_used_as_a_font_is_refused() {
    let dir = TempDir::new().unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let text = dir.path().join("texte.ttf");
    std::fs::write(&text, "Pas une police").unwrap();
    for path in [text, dir.path().join("absent.ttf")] {
        assert_eq!(engine.import_font(&path), Err(ProjectError::UnreadableFont));
    }
    let variable = Path::new("/System/Library/Fonts/SFNS.ttf");
    let refused = engine.import_font(variable);
    assert_eq!(refused, Err(ProjectError::VariableFont));
    assert!(engine.fonts().iter().all(|font| !font.imported));
}

#[tokio::test]
async fn a_font_that_is_gone_is_reported_before_the_launch() {
    let scene = Scene::new(black, 0.0, 0.2).await;
    let settings = IntroSettings {
        font: "disparue".to_owned(),
        ..intro(1)
    };
    scene.engine.set_intro(&scene.project.id, settings).unwrap();

    let refused = scene.generate(0).await;

    assert_eq!(refused, Err(GenerationError::FontNotFound));
    assert!(common::files(&scene.exports).is_empty());
}

#[tokio::test]
async fn a_title_that_cannot_be_drawn_does_not_prevent_the_generation() {
    let scene = Scene::new(three_colors, 0.0, 0.2).await;
    let id = &scene.project.id;
    let clip = &scene.project.clips[0].id;
    scene.engine.set_intro(id, intro(1)).unwrap();
    let draft = common::draft("\u{1}", 0.0, 0.2);
    scene.engine.update_clip(id, clip, draft).unwrap();

    let export = scene.generate(0).await.unwrap().path;

    // The rest of the intro is there, without an empty label.
    let image = &images(&export, &[2])[0];
    assert!(is_close(at(image, 20, 960), [255, 0, 0]));
    assert_eq!(limits(image, LABEL), None);
}

#[tokio::test]
async fn a_duration_out_of_range_is_brought_back_to_the_clip() {
    let scene = Scene::new(three_colors, 0.0, 1.2).await;
    let id = &scene.project.id;
    for (seconds, with_label) in [(0, [true, false]), (u32::MAX, [true, true])] {
        scene.engine.set_intro(id, intro(seconds)).unwrap();

        let export = scene.generate(0).await.unwrap().path;

        let labels = images(&export, &[0, 35]);
        let labels: Vec<bool> = labels.iter().map(|image| has_label(image)).collect();
        assert_eq!(labels, with_label, "{seconds}");
    }
}

/// Red and blue are in the reverse order in the files of the subtitles.
#[tokio::test]
async fn an_asymmetric_color_is_the_same_in_the_export() {
    let orange = Color::new(0xff, 0x80, 0x00);
    let (scene, settings) = spoken().await;
    let id = &scene.project.id;
    let subtitles = SubtitleSettings {
        highlight_color: orange,
        ..settings
    };
    scene.engine.set_subtitles(id, subtitles).unwrap();
    let settings = IntroSettings {
        color: orange,
        ..intro(1)
    };
    scene.engine.set_intro(id, settings).unwrap();

    let export = scene.generate(0).await.unwrap().path;

    // The label, then the word on its own.
    let images = images(&export, &[2, 68]);
    for image in images {
        assert!(limits(&image, [0xff, 0x80, 0x00]).is_some());
        assert_eq!(limits(&image, [0x00, 0x80, 0xff]), None);
    }
}

#[test]
fn a_color_is_written_as_in_the_interface() {
    let read = |text: &str| serde_json::from_value::<Color>(text.into());

    assert_eq!(read("#ff8001").unwrap(), Color::new(255, 128, 1));
    assert_eq!(read("#FF8001").unwrap(), Color::new(255, 128, 1));
    let written = serde_json::to_value(Color::new(255, 128, 1)).unwrap();
    assert_eq!(written, "#ff8001");
    for text in [
        "",
        "ff8001",
        "#ff80",
        "#ff800100",
        "#+f8001",
        "#éé80",
        "red",
    ] {
        assert!(read(text).is_err(), "{text}");
    }
}

/// A font that the filter does not find is replaced by another one without any error: two of
/// them would then have the same width.
#[tokio::test]
async fn every_font_of_the_list_is_really_drawn() {
    let (scene, settings) = spoken().await;
    let id = &scene.project.id;
    let mut widths = Vec::new();
    for font in scene.engine.fonts() {
        let settings = SubtitleSettings {
            font: font.id,
            ..settings.clone()
        };
        scene.engine.set_subtitles(id, settings).unwrap();
        let export = scene.generate(0).await.unwrap().path;
        let [left, right, ..] = limits(&images(&export, &[68])[0], HIGHLIGHT).unwrap();
        widths.push((right - left, font.name));
    }
    widths.sort();
    let same = widths.windows(2).find(|pair| pair[0].0 == pair[1].0);
    assert_eq!(same, None, "{widths:?}");
}

#[tokio::test]
async fn a_damaged_imported_font_leaves_the_list_and_is_reported() {
    let (scene, settings) = spoken().await;
    let engine = &scene.engine;
    let file = Path::new(SYSTEM_FONTS).join("Georgia Bold.ttf");
    let font = engine.import_font(&file).unwrap().id;
    let copies = scene._dir.path().join("data/fonts");
    let copy = copies.join(&common::files(&copies)[0]);
    std::fs::write(copy, "endommagée").unwrap();

    assert!(engine.fonts().iter().all(|known| !known.imported));
    let settings = SubtitleSettings { font, ..settings };
    engine.set_subtitles(&scene.project.id, settings).unwrap();
    assert_eq!(scene.generate(0).await, Err(GenerationError::FontNotFound));
}

#[tokio::test]
async fn a_font_that_cannot_be_copied_is_reported() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    std::fs::create_dir(&app_data).unwrap();
    // The folder of the fonts cannot be created.
    std::fs::write(app_data.join("fonts"), "").unwrap();
    let engine = open_engine(&app_data);

    let refused = engine.import_font(&Path::new(SYSTEM_FONTS).join("Georgia Bold.ttf"));

    assert!(
        matches!(refused, Err(ProjectError::NotSaved { .. })),
        "{refused:?}"
    );
}

#[tokio::test]
async fn an_intro_needs_an_ffmpeg_that_writes_text() {
    let scene = Scene::new(black, 0.0, 0.2).await;
    scene.engine.set_intro(&scene.project.id, intro(1)).unwrap();
    let tools = scene._dir.path().join("tools");
    std::fs::create_dir(&tools).unwrap();
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *-filters*) echo ' .. scale V->V' ;; *) exec '{}' \"$@\" ;; esac\n",
        find_tool("ffmpeg").display()
    );
    let ffmpeg = tools.join("ffmpeg");
    std::fs::write(&ffmpeg, script).unwrap();
    std::fs::set_permissions(&ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(find_tool("ffprobe"), tools.join("ffprobe")).unwrap();
    let search = SearchPaths {
        known_dirs: vec![tools],
        ..SearchPaths::system()
    };
    let engine = Engine::open(scene._dir.path().join("data"), search);

    let refused = common::generate_clip(&engine, &scene.project, 0).await;

    assert_eq!(refused, Err(GenerationError::IntroUnavailable));
    // Without the intro, nothing has to be written.
    let settings = IntroSettings {
        enabled: false,
        ..intro(1)
    };
    engine.set_intro(&scene.project.id, settings).unwrap();
    common::generate_clip(&engine, &scene.project, 0)
        .await
        .unwrap();
}
