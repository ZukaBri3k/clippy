//! Tests de la génération d'un clip, tous écrits à travers la façade du moteur, avec le
//! vrai FFmpeg. Les vidéos de test portent des repères qui permettent de vérifier les
//! coupes et le cadrage dans le fichier produit.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use clippy_lib::engine::{
    ClipDraft, Engine, Export, GenerationError, Progress, Project, ProjectError, SearchPaths,
};
use common::{create_project, find_tool, generate, generate_video, open_engine};
use tempfile::TempDir;

#[tokio::test]
async fn the_destination_is_kept_with_the_project() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let id = create_project(&engine, dir.path()).await;
    let created = engine.last_project().unwrap().unwrap();
    assert_eq!(created.render_settings.destination, None);

    let exports = dir.path().join("Mes clips de l'été");
    let project = engine.set_destination(&id, &exports).unwrap();

    assert_eq!(project.render_settings.destination, Some(exports));
    assert_eq!(open_engine(&app_data).last_project(), Ok(Some(project)));
}

#[tokio::test]
async fn the_framing_is_centred_at_first_and_kept_with_the_project() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let id = create_project(&engine, dir.path()).await;
    let created = engine.last_project().unwrap().unwrap();
    assert_eq!(created.render_settings.framing, 0.5);

    let project = engine.set_framing(&id, 0.2).unwrap();

    assert_eq!(project.render_settings.framing, 0.2);
    assert_eq!(open_engine(&app_data).last_project(), Ok(Some(project)));
}

/// Reads entries of the FFprobe report, one `name=value` per line.
fn probe(file: &Path, entries: &str) -> Vec<String> {
    let output = run(
        "ffprobe",
        &[
            "-v",
            "error",
            "-of",
            "default=nw=1",
            "-show_entries",
            entries,
        ],
        file,
        &[],
    );
    let output = String::from_utf8(output).unwrap();
    output.lines().map(str::to_owned).collect()
}

/// Runs a tool of the reference FFmpeg on a file and returns what it prints.
fn run(tool: &str, before: &[&str], file: &Path, after: &[&str]) -> Vec<u8> {
    let output = Command::new(find_tool(tool))
        .args(before)
        .arg(file)
        .args(after)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{tool} : {errors}");
    output.stdout
}

/// The duration of each stream of an export, image then sound, in seconds.
fn durations(export: &Path) -> Vec<f64> {
    probe(export, "stream=duration")
        .iter()
        .map(|line| line.strip_prefix("duration=").unwrap().parse().unwrap())
        .collect()
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// A project whose exports go to a new folder, with one clip.
struct Scene {
    engine: Engine,
    project: Project,
    exports: PathBuf,
    _dir: TempDir,
}

impl Scene {
    /// `video` generates the source at the given path.
    async fn new(video: impl FnOnce(PathBuf) -> PathBuf, start: f64, end: f64) -> Self {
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
    async fn generate(&self, index: usize) -> Result<Export, GenerationError> {
        let clip = &self.project.clips[index].id;
        self.engine
            .generate_clip(&self.project.id, clip, |_| {})
            .await
    }
}

fn draft(title: &str, start: f64, end: f64) -> ClipDraft {
    ClipDraft {
        title: title.to_owned(),
        start,
        end,
    }
}

#[tokio::test]
async fn an_export_has_the_expected_format_and_duration() {
    // At 25 images per second, no image of the source falls on the end of this clip.
    let scene = Scene::new(generate_video, 0.31, 1.75).await;

    let export = scene.generate(0).await.unwrap();

    assert_eq!(export.path, scene.exports.join("001_le-but.mp4"));
    assert_eq!(files(&scene.exports), ["001_le-but.mp4"]);
    assert_eq!(
        probe(
            &export.path,
            "stream=codec_name,width,height,pix_fmt,sample_aspect_ratio,r_frame_rate,\
             avg_frame_rate,sample_rate,channels"
        ),
        [
            "codec_name=h264",
            "width=1080",
            "height=1920",
            "sample_aspect_ratio=1:1",
            "pix_fmt=yuv420p",
            "r_frame_rate=30/1",
            "avg_frame_rate=30/1",
            "codec_name=aac",
            "sample_rate=48000",
            "channels=2",
            "r_frame_rate=0/0",
            "avg_frame_rate=0/0",
        ]
    );
    let format = probe(&export.path, "format=format_name");
    assert!(format[0].contains("mp4"), "{format:?}");
    for duration in durations(&export.path) {
        assert!((duration - 1.44).abs() <= 1.0 / 30.0, "{duration}");
    }
    // The header comes first, so that platforms can read the file while it arrives.
    let content = std::fs::read(&export.path).unwrap();
    let position = |name: &[u8]| content.windows(4).position(|part| part == name);
    assert!(position(b"moov") < position(b"mdat"));
}

/// Decodes an export with FFmpeg and returns the raw result.
fn decode(export: &Path, arguments: &str) -> Vec<u8> {
    let arguments: Vec<&str> = arguments.split_whitespace().chain(["-"]).collect();
    run("ffmpeg", &["-v", "error", "-i"], export, &arguments)
}

/// The brightness of each image, from 0 to 255.
fn brightness(export: &Path) -> Vec<u8> {
    decode(
        export,
        "-map 0:v -vf scale=1:1:flags=area,format=gray -f rawvideo",
    )
}

/// Whether each hundredth of a second has sound.
fn sound(export: &Path) -> Vec<bool> {
    decode(export, "-map 0:a -ac 1 -ar 48000 -f s16le")
        .chunks(960)
        .map(|chunk| {
            let (samples, _) = chunk.as_chunks::<2>();
            let loudest = samples
                .iter()
                .map(|sample| i16::from_le_bytes(*sample).unsigned_abs())
                .max();
            loudest.unwrap() > 500
        })
        .collect()
}

/// Four seconds with a single key image. The image is black, then grey between 1 and 2 s,
/// then white. The sound is only heard while the image is grey.
fn generate_landmarks(output: PathBuf) -> PathBuf {
    generate(
        "-f lavfi -i color=black:s=320x180:r=25:d=1 -f lavfi -i color=gray:s=320x180:r=25:d=1 \
         -f lavfi -i color=white:s=320x180:r=25:d=2 -f lavfi -i sine=d=4 \
         -filter_complex [0][1][2]concat=n=3[v];[3]volume=8,volume=0:enable='lt(t,1)+gte(t,2)'[a] \
         -map [v] -map [a] -c:v libx264 -g 1000 -pix_fmt yuv420p -c:a aac",
        output,
    )
}

#[tokio::test]
async fn the_cut_falls_on_the_requested_times() {
    let scene = Scene::new(generate_landmarks, 1.0, 2.0).await;
    let id = &scene.project.id;
    scene.engine.add_clip(id, draft("", 0.5, 1.5)).unwrap();
    let project = scene.engine.add_clip(id, draft("", 1.5, 2.5)).unwrap();
    let scene = Scene { project, ..scene };

    // Exactly the grey part: neither the image before nor the one after.
    let grey = scene.generate(0).await.unwrap().path;
    let images = brightness(&grey);
    assert_eq!(images.len(), 30);
    assert!(
        images.iter().all(|image| (100..160).contains(image)),
        "{images:?}"
    );
    let heard = sound(&grey);
    assert!(heard[2..98].iter().all(|heard| *heard), "{heard:?}");

    let before = scene.generate(1).await.unwrap().path;
    let change = brightness(&before).iter().position(|image| *image > 60);
    assert_eq!(change, Some(15));
    let change = sound(&before).iter().position(|heard| *heard).unwrap();
    assert!((48..=52).contains(&change), "{change}");

    let after = scene.generate(2).await.unwrap().path;
    let change = brightness(&after).iter().position(|image| *image > 200);
    assert_eq!(change, Some(15));
    let end = sound(&after).iter().rposition(|heard| *heard).unwrap();
    assert!((48..=52).contains(&end), "{end}");
}

/// A grey image with a white square of 120 pixels in its centre.
fn generate_square(width: u32, height: u32, pixel_ratio: &str, output: PathBuf) -> PathBuf {
    generate(
        &format!(
            "-f lavfi -i color=gray:s={width}x{height}:r=25:d=0.4 \
             -vf drawbox=x=(iw-w)/2:y=(ih-h)/2:w=120/({pixel_ratio}):h=120:color=white:t=fill,setsar={pixel_ratio} \
             -c:v libx264 -pix_fmt yuv420p"
        ),
        output,
    )
}

#[tokio::test]
async fn the_image_fills_the_export_without_bands_nor_distortion() {
    let rotated = |output: PathBuf| {
        let video = generate_square(360, 640, "1", output.with_extension("original.mp4"));
        generate(
            &format!("-display_rotation 90 -i {} -c copy", video.display()),
            output,
        )
    };
    type Generate = Box<dyn FnOnce(PathBuf) -> PathBuf>;
    let square = |width, height, pixel_ratio| -> Generate {
        Box::new(move |output| generate_square(width, height, pixel_ratio, output))
    };
    // The side of the square once the largest 9:16 zone is enlarged to 1080 × 1920.
    for (name, video, side) in [
        ("horizontal", square(640, 360, "1"), 640),
        ("vertical", square(360, 640, "1"), 360),
        ("narrower than 9:16", square(240, 640, "1"), 540),
        ("wide pixels", square(480, 360, "4/3"), 640),
        ("rotated", Box::new(rotated) as Generate, 640),
    ] {
        let scene = Scene::new(video, 0.0, 0.4).await;
        let export = scene.generate(0).await.unwrap().path;

        let image = decode(&export, "-frames:v 1 -vf format=gray -f rawvideo");
        let at = |x: usize, y: usize| image[y * 1080 + x];
        for (x, y) in [
            (0, 0),
            (1079, 0),
            (0, 1919),
            (1079, 1919),
            (540, 0),
            (0, 960),
        ] {
            assert!((100..160).contains(&at(x, y)), "{name} : {x}, {y}");
        }
        let row: Vec<usize> = (0..1080).filter(|x| at(*x, 960) > 190).collect();
        let column: Vec<usize> = (0..1920).filter(|y| at(540, *y) > 190).collect();
        // One pixel of these small sources becomes five in the export.
        for (white, centre) in [(row, 540), (column, 960)] {
            let (first, last) = (white[0], white[white.len() - 1]);
            assert!(white.len().abs_diff(side) <= 8, "{name} : {}", white.len());
            assert!(
                ((first + last) / 2).abs_diff(centre) <= 8,
                "{name} : {first}"
            );
        }
    }
}

/// A grey image, 640 × 360 once displayed, with three white bars 20 pixels wide: against
/// the left edge, in the centre and against the right edge.
fn generate_bars(width: u32, pixel_ratio: &str, output: PathBuf) -> PathBuf {
    let bar = |x: &str| format!("drawbox=x={x}:y=0:w=iw/32:h=ih:color=white:t=fill");
    let bars = [bar("0"), bar("(iw-w)/2"), bar("iw-w")].join(",");
    generate(
        &format!(
            "-f lavfi -i color=gray:s={width}x360:r=25:d=0.4 -vf {bars},setsar={pixel_ratio} \
             -c:v libx264 -pix_fmt yuv420p"
        ),
        output,
    )
}

/// The white columns of the first image of an export, from the first to the last.
fn white_columns(export: &Path) -> (usize, usize) {
    let image = decode(export, "-frames:v 1 -vf format=gray -f rawvideo");
    let middle = &image[960 * 1080..961 * 1080];
    let first = middle.iter().position(|pixel| *pixel > 190).unwrap();
    let last = middle.iter().rposition(|pixel| *pixel > 190).unwrap();
    // A single bar is visible.
    assert!(middle[first..=last].iter().all(|pixel| *pixel > 190));
    (first, last)
}

#[tokio::test]
async fn the_export_shows_the_zone_chosen_by_the_framing() {
    for (width, pixel_ratio) in [(640, "1"), (480, "4/3")] {
        let video = |output| generate_bars(width, pixel_ratio, output);
        let scene = Scene::new(video, 0.0, 0.4).await;
        // The zone is 202.5 pixels wide and can move by 437.5. One pixel of the source
        // becomes 5.33 in the export.
        for (framing, expected) in [
            (0.0, (0, 106)),
            (0.4, (720, 826)),
            (0.5, (487, 593)),
            (1.0, (973, 1079)),
            // The zone never leaves the image.
            (-3.0, (0, 106)),
            (7.0, (973, 1079)),
        ] {
            scene
                .engine
                .set_framing(&scene.project.id, framing)
                .unwrap();
            let export = scene.generate(0).await.unwrap().path;
            let (first, last) = white_columns(&export);
            assert!(
                first.abs_diff(expected.0) <= 12 && last.abs_diff(expected.1) <= 12,
                "{width}, {framing} : {first} - {last}"
            );
            // Nothing is lost at the edges of the image.
            if framing <= 0.0 {
                assert_eq!(first, 0, "{width}");
            } else if framing >= 1.0 {
                assert_eq!(last, 1079, "{width}");
            }
        }
    }
}

#[tokio::test]
async fn an_image_that_is_not_wider_than_the_zone_ignores_the_framing() {
    for width in [240, 360] {
        let video = |output| generate_square(width, 640, "1", output);
        let scene = Scene::new(video, 0.0, 0.4).await;
        for framing in [0.0, 1.0] {
            scene
                .engine
                .set_framing(&scene.project.id, framing)
                .unwrap();
            let export = scene.generate(0).await.unwrap().path;
            let (first, last) = white_columns(&export);
            assert!(((first + last) / 2).abs_diff(540) <= 8, "{width} : {first}");
        }
    }
}

#[tokio::test]
async fn a_missing_sound_becomes_silence() {
    // The first source has no sound at all, the second one stops after half a second.
    let silent = |output| {
        generate(
            "-f lavfi -i testsrc2=s=320x240:r=25:d=2 -c:v libx264 -pix_fmt yuv420p",
            output,
        )
    };
    let shorter = |output| {
        generate(
            "-f lavfi -i testsrc2=s=320x240:r=25:d=2 -f lavfi -i sine=d=0.5 -af volume=8 \
             -c:v libx264 -pix_fmt yuv420p -c:a aac",
            output,
        )
    };
    let silent = Scene::new(silent, 0.2, 1.2).await;
    let partial = Scene::new(shorter, 0.2, 1.2).await;
    let after = Scene::new(shorter, 0.8, 1.8).await;

    for (scene, heard_until) in [(silent, 0), (partial, 30), (after, 0)] {
        let export = scene.generate(0).await.unwrap().path;
        let durations = durations(&export);
        assert_eq!(durations.len(), 2);
        assert!((durations[1] - 1.0).abs() <= 1.0 / 30.0, "{durations:?}");
        let heard = sound(&export).iter().filter(|heard| **heard).count();
        assert!(heard.abs_diff(heard_until) <= 3, "{heard}");
    }
}

/// The recording of a still screen only holds an image when something changes.
#[tokio::test]
async fn an_image_displayed_for_a_long_time_fills_the_clip() {
    let still = |output| {
        generate(
            "-f lavfi -i color=black:s=320x180:r=25:d=1 -f lavfi -i color=white:s=320x180:r=25:d=5 \
             -filter_complex [0][1]concat,select=not(mod(n\\,25))*lt(n\\,26)+eq(n\\,149) \
             -fps_mode vfr -c:v libx264 -pix_fmt yuv420p",
            output,
        )
    };
    let scene = Scene::new(still, 2.0, 4.0).await;

    let export = scene.generate(0).await.unwrap().path;

    let images = brightness(&export);
    assert_eq!(images.len(), 60);
    assert!(images.iter().all(|image| *image > 200), "{images:?}");
}

#[tokio::test]
async fn an_export_is_named_after_the_position_and_the_title() {
    let scene = Scene::new(generate_video, 0.0, 0.2).await;
    let id = &scene.project.id;
    let long = "très ".repeat(40);
    let mut project = scene.project.clone();
    for title in ["  L'ÉTÉ à Nîmes : 100 % cœur ! ", "../../etc", "🎉", &long] {
        project = scene.engine.add_clip(id, draft(title, 0.0, 0.2)).unwrap();
    }
    let scene = Scene { project, ..scene };

    let mut names = Vec::new();
    for index in 1..5 {
        let export = scene.generate(index).await.unwrap();
        assert_eq!(export.renamed_from, None);
        assert_eq!(export.path.parent(), Some(&*scene.exports));
        names.push(
            export
                .path
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned(),
        );
    }

    assert_eq!(
        names[..3],
        [
            "002_l-ete-a-nimes-100-coeur.mp4",
            "003_etc.mp4",
            "004_clip.mp4"
        ]
    );
    assert!(names[3].starts_with("005_tres-tres-"));
    assert!(
        names[3].ends_with("-tres.mp4") && names[3].len() < 80,
        "{}",
        names[3]
    );
}

#[tokio::test]
async fn an_existing_file_is_never_replaced_and_the_new_name_is_reported() {
    let scene = Scene::new(generate_video, 0.0, 0.2).await;
    let existing = scene.exports.join("001_le-but.mp4");
    std::fs::write(&existing, "À garder").unwrap();

    let second = scene.generate(0).await.unwrap();
    let third = scene.generate(0).await.unwrap();

    assert_eq!(second.path, scene.exports.join("001_le-but-2.mp4"));
    assert_eq!(second.renamed_from.as_deref(), Some("001_le-but.mp4"));
    assert_eq!(third.path, scene.exports.join("001_le-but-3.mp4"));
    assert_eq!(std::fs::read_to_string(&existing).unwrap(), "À garder");
    assert_eq!(
        files(&scene.exports),
        ["001_le-but-2.mp4", "001_le-but-3.mp4", "001_le-but.mp4"]
    );
}

#[tokio::test]
async fn special_characters_in_the_paths_change_nothing() {
    let dir = TempDir::new().unwrap();
    let folder = dir
        .path()
        .join("L'été : \"100%\" [à l'eau], $HOME; 'fin' \\ %03d");
    let exports = folder.join("Mes exports d'août");
    std::fs::create_dir_all(&exports).unwrap();
    let engine = open_engine(&dir.path().join("data"));
    let video = generate_video(folder.join("-i l'accroche.mp4"));
    let id = engine.create_project(&video).await.unwrap().id;
    engine.set_destination(&id, &exports).unwrap();
    let project = engine.add_clip(&id, draft("L'été", 0.0, 0.2)).unwrap();

    let export = engine
        .generate_clip(&id, &project.clips[0].id, |_| {})
        .await
        .unwrap();

    assert_eq!(export.path, exports.join("001_l-ete.mp4"));
    assert_eq!(files(&exports), ["001_l-ete.mp4"]);
}

#[tokio::test]
async fn the_source_is_not_modified_and_its_metadata_are_not_published() {
    let described = |output| {
        generate(
            "-f lavfi -i testsrc2=s=320x240:r=25:d=1 -metadata location=+48.8584+002.2945/ \
             -metadata title=Secret -c:v libx264 -pix_fmt yuv420p",
            output,
        )
    };
    let scene = Scene::new(described, 0.0, 0.5).await;
    let source = &scene.project.source.path;
    let content = std::fs::read(source).unwrap();
    let modified = std::fs::metadata(source).unwrap().modified().unwrap();
    assert!(probe(source, "format_tags").contains(&"TAG:title=Secret".to_owned()));

    let export = scene.generate(0).await.unwrap().path;

    assert_eq!(std::fs::read(source).unwrap(), content);
    assert_eq!(
        std::fs::metadata(source).unwrap().modified().unwrap(),
        modified
    );
    let tags = probe(&export, "format_tags").join("\n");
    assert!(
        !tags.contains("Secret") && !tags.contains("48.8584"),
        "{tags}"
    );
}

#[tokio::test]
async fn the_progress_goes_through_each_step_to_the_end() {
    let scene = Scene::new(
        |output| {
            generate(
                "-f lavfi -i testsrc2=s=640x360:r=25:d=20 -c:v libx264 -pix_fmt yuv420p",
                output,
            )
        },
        0.0,
        20.0,
    )
    .await;
    let received = std::sync::Mutex::new(Vec::new());

    scene
        .engine
        .generate_clip(&scene.project.id, &scene.project.clips[0].id, |progress| {
            // The final name only appears once the file is verified.
            assert!(!files(&scene.exports).contains(&"001_le-but.mp4".to_owned()));
            received.lock().unwrap().push(progress);
        })
        .await
        .unwrap();

    let received = received.into_inner().unwrap();
    assert_eq!(received.first(), Some(&Progress::Preparation));
    assert_eq!(received.last(), Some(&Progress::Verification));
    let ratios: Vec<f64> = received[1..received.len() - 1]
        .iter()
        .map(|progress| match progress {
            Progress::Rendering { ratio } => *ratio,
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(ratios.is_sorted(), "{ratios:?}");
    assert!(
        ratios.iter().any(|ratio| *ratio > 0.0 && *ratio < 1.0),
        "{ratios:?}"
    );
    assert_eq!(ratios.last(), Some(&1.0));
}

#[tokio::test]
async fn a_generation_that_cannot_start_explains_why() {
    let scene = Scene::new(generate_video, 0.0, 0.2).await;
    let (engine, id) = (&scene.engine, &scene.project.id);
    let exports = scene.exports.clone();

    assert_eq!(
        engine.generate_clip(id, "unknown", |_| {}).await,
        Err(GenerationError::Project {
            error: ProjectError::ClipNotFound
        })
    );

    set_writable(&exports, false);
    let refused = scene.generate(0).await;
    set_writable(&exports, true);
    assert!(
        matches!(&refused, Err(GenerationError::DestinationNotWritable { path, .. }) if *path == exports),
        "{refused:?}"
    );

    std::fs::remove_dir(&exports).unwrap();
    assert_eq!(
        scene.generate(0).await,
        Err(GenerationError::DestinationNotFound { path: exports })
    );

    let source = scene.project.source.path.clone();
    std::fs::remove_file(&source).unwrap();
    assert_eq!(
        scene.generate(0).await,
        Err(GenerationError::SourceNotFound { path: source })
    );
}

#[tokio::test]
async fn a_destination_and_ffmpeg_are_required() {
    let dir = TempDir::new().unwrap();
    let app_data = dir.path().join("data");
    let engine = open_engine(&app_data);
    let id = create_project(&engine, dir.path()).await;
    let project = engine.add_clip(&id, draft("Le but", 0.0, 0.2)).unwrap();
    let clip = &project.clips[0].id;

    assert_eq!(
        engine.generate_clip(&id, clip, |_| {}).await,
        Err(GenerationError::DestinationNotChosen)
    );
    engine.set_destination(&id, dir.path()).unwrap();
    assert_eq!(
        Engine::open(&app_data, SearchPaths::default())
            .generate_clip(&id, clip, |_| {})
            .await,
        Err(GenerationError::FfmpegUnavailable)
    );
}

#[tokio::test]
async fn a_failed_render_leaves_no_file_and_gives_the_report_of_ffmpeg() {
    let scene = Scene::new(generate_video, 0.0, 1.0).await;
    std::fs::write(&scene.project.source.path, "Ceci n'est plus une vidéo.").unwrap();

    let failed = scene.generate(0).await;

    let Err(GenerationError::RenderFailed { log }) = failed else {
        panic!("{failed:?}")
    };
    assert!(log.contains("Invalid data"), "{log}");
    assert_eq!(files(&scene.exports), Vec::<String>::new());
}

fn set_writable(dir: &Path, writable: bool) {
    let mode = if writable { 0o755 } else { 0o555 };
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[tokio::test]
async fn a_clip_before_the_first_image_shows_that_image() {
    let late = |output| {
        generate(
            "-f lavfi -i sine=d=3 -itsoffset 2 -f lavfi -i color=white:s=320x180:r=25:d=2 \
             -map 1 -map 0 -c:v libx264 -pix_fmt yuv420p -c:a aac",
            output,
        )
    };
    let scene = Scene::new(late, 0.0, 1.0).await;

    let export = scene.generate(0).await.unwrap().path;

    let images = brightness(&export);
    assert_eq!(images.len(), 30);
    assert!(images.iter().all(|image| *image > 200), "{images:?}");
}

/// Some phones record brightness from 0 to 255 instead of 16 to 235.
#[tokio::test]
async fn a_full_range_source_gives_a_standard_export() {
    let full_range = |output| {
        generate(
            "-f lavfi -i testsrc2=s=320x240:r=25:d=0.4 -vf scale=out_range=pc,format=yuvj420p \
             -c:v libx264 -color_range pc",
            output,
        )
    };
    let scene = Scene::new(full_range, 0.0, 0.4).await;
    let format = "stream=pix_fmt";
    assert_eq!(
        probe(&scene.project.source.path, format),
        ["pix_fmt=yuvj420p"]
    );

    let export = scene.generate(0).await.unwrap().path;

    assert_eq!(probe(&export, format), ["pix_fmt=yuv420p"]);
}

#[tokio::test]
async fn only_one_clip_is_rendered_at_a_time() {
    let scene = Scene::new(generate_video, 0.0, 1.0).await;
    let (project, clip) = (&scene.project.id, &scene.project.clips[0].id);
    let received = std::sync::Mutex::new(Vec::new());
    let generate = |name: &'static str| {
        let received = &received;
        scene.engine.generate_clip(project, clip, move |progress| {
            if progress != Progress::Preparation {
                received.lock().unwrap().push(name);
            }
        })
    };

    let (first, second) = tokio::join!(generate("first"), generate("second"));

    assert_ne!(first.unwrap().path, second.unwrap().path);
    let mut order = received.into_inner().unwrap();
    order.dedup();
    assert_eq!(order.len(), 2, "{order:?}");
}
