//! Tests de l'aperçu du cadrage, écrits à travers la façade du moteur, avec le vrai FFmpeg et
//! des visages simulés. La luminosité des sources indique la position dans l'image : celle
//! d'un export dit donc quelle zone il montre.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clippy_lib::engine::{
    Face, FramingLayout, FramingMode, GenerationError, Image, ProjectError, Step,
};
use common::faces::{data_dir, face, generate_ramp, set_mode, speaker, steps, with_faces};
use common::{Scene, draft, files, generate, ids, jobs};

#[tokio::test]
async fn a_clip_is_analysed_without_being_generated_and_its_generation_uses_the_analysis() {
    let faces = |image: &Image| Ok(vec![speaker(0.7, 0.3, image.time, true)]);
    let video = |output| generate_ramp(1.0, output);
    let (scene, images) = with_faces(false, video, (0.2, 0.7), faces).await;
    let Scene {
        engine, project, ..
    } = &scene;
    let clip = &project.clips[0].id;
    assert_eq!(engine.framing_preview(&project.id, clip), Ok(None));
    let ratios = Mutex::new(Vec::new());

    engine
        .analyse_clip(&project.id, clip, |ratio| {
            ratios.lock().unwrap().push(ratio)
        })
        .await
        .unwrap();

    let ratios = ratios.into_inner().unwrap();
    assert!(ratios.is_sorted(), "{ratios:?}");
    assert_eq!(ratios.last(), Some(&1.0));
    assert_eq!(images.load(Ordering::SeqCst), 15);
    assert!(engine.framing_preview(&project.id, clip).unwrap().is_some());
    assert!(jobs(&scene).is_empty());
    assert_eq!(files(&scene.exports), [""; 0]);

    scene.generate(0).await.unwrap();
    assert_eq!(images.load(Ordering::SeqCst), 15);
    assert_eq!(
        steps(&scene, 0),
        [Step::Preparation, Step::Rendering, Step::Verification]
    );
}

#[tokio::test]
async fn an_analysis_is_cancelled_or_stopped_with_the_application() {
    for closed in [false, true] {
        // Slow enough to last much longer than the test.
        let faces = |_: &Image| {
            std::thread::sleep(Duration::from_millis(100));
            Ok(vec![face(0.5, 0.3)])
        };
        let video = |output| generate_ramp(20.0, output);
        let (scene, images) = with_faces(false, video, (0.0, 20.0), faces).await;
        let (project, clip) = (&scene.project.id, &scene.project.clips[0].id);
        let started = tokio::sync::Notify::new();

        let analysis = scene.engine.analyse_clip(project, clip, |ratio| {
            if ratio > 0.0 {
                started.notify_one();
            }
        });
        let stop = async {
            started.notified().await;
            scene.engine.cancel_analysis("unknown");
            if closed {
                scene.engine.interrupt_generation().await;
            } else {
                scene.engine.cancel_analysis(clip);
            }
        };
        let (result, ()) = tokio::join!(analysis, stop);

        assert_eq!(result, Err(GenerationError::AnalysisCancelled));
        assert_eq!(scene.engine.framing_preview(project, clip), Ok(None));
        assert!(!data_dir(&scene).join("analyses").exists());
        // The detection stopped too, after the image in progress at the latest.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let analysed = images.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(images.load(Ordering::SeqCst), analysed);
    }
}

#[tokio::test]
async fn each_passage_tells_when_someone_else_is_shown() {
    let faces = |image: &Image| {
        let left = image.time < 2.0;
        Ok(vec![
            speaker(0.25, 0.3, image.time, left),
            speaker(0.75, 0.3, image.time, !left),
        ])
    };
    let video = |output| generate_ramp(6.0, output);
    let (scene, _) = with_faces(false, video, (1.0, 5.0), faces).await;
    let (project, clip) = (&scene.project.id, &scene.project.clips[0].id);
    let engine = &scene.engine;
    engine.analyse_clip(project, clip, |_| {}).await.unwrap();

    let passages = engine.framing_preview(project, clip).unwrap();
    let passages = passages.unwrap().passages;

    // There is no cut in the source: only the person changes.
    let layouts: Vec<_> = passages.iter().map(|passage| passage.layout).collect();
    assert_eq!(layouts, [FramingLayout::Full; 2]);
    assert_eq!((passages[0].start, passages[1].end), (1.0, 5.0));
    assert_eq!(passages[0].end, passages[1].start);
    let change = passages[1].start;
    assert!((change - 3.0).abs() < 0.3, "{change}");
}

fn centred_face(_: &Image) -> Result<Vec<Face>, String> {
    Ok(vec![face(0.5, 0.3)])
}

#[tokio::test]
async fn the_preview_is_forgotten_when_the_limits_or_the_source_change() {
    let video = |output| generate_ramp(1.0, output);
    let (scene, _) = with_faces(false, video, (0.0, 0.5), centred_face).await;
    let (project, clip) = (&scene.project.id, &scene.project.clips[0].id);
    let engine = &scene.engine;
    let is_known = || engine.framing_preview(project, clip).unwrap().is_some();
    // A generation gives it too.
    scene.generate(0).await.unwrap();
    assert!(is_known());

    let rename = draft("Autre", 0.0, 0.5);
    engine.update_clip(project, clip, rename).unwrap();
    assert!(is_known());

    let limits = draft("Autre", 0.1, 0.6);
    engine.update_clip(project, clip, limits).unwrap();
    assert!(!is_known());
    engine.analyse_clip(project, clip, |_| {}).await.unwrap();
    assert!(is_known());

    // Another video at the same place, then somewhere else.
    generate_ramp(1.2, scene.project.source.path.clone());
    assert!(!is_known());
    engine.analyse_clip(project, clip, |_| {}).await.unwrap();
    assert!(is_known());
    let other = generate_ramp(1.2, scene.exports.with_file_name("other.mp4"));
    engine.replace_source(project, &other).await.unwrap();
    assert!(!is_known());
}

#[tokio::test]
async fn a_clip_is_analysed_once_when_it_is_generated_meanwhile() {
    let video = |output| generate_ramp(1.0, output);
    let (scene, images) = with_faces(false, video, (0.0, 0.5), centred_face).await;
    let (project, clip) = (&scene.project.id, &scene.project.clips[0].id);

    let analysis = scene.engine.analyse_clip(project, clip, |_| {});
    let (analysed, generated) = tokio::join!(analysis, scene.generate(0));

    analysed.unwrap();
    generated.unwrap();
    assert_eq!(images.load(Ordering::SeqCst), 15);
}

#[tokio::test]
async fn a_framing_without_faces_has_no_preview() {
    let video = |output| generate_ramp(1.0, output);
    let (scene, manual_images) = with_faces(false, video, (0.0, 0.5), centred_face).await;
    set_mode(&scene, &ids(&scene), FramingMode::Manual);
    let video = |output| {
        generate(
            "-f lavfi -i testsrc2=s=360x640:r=25:d=1 -c:v libx264 -pix_fmt yuv420p",
            output,
        )
    };
    let (narrow, narrow_images) = with_faces(false, video, (0.0, 0.5), centred_face).await;

    for (scene, images) in [(scene, manual_images), (narrow, narrow_images)] {
        let (project, clip) = (&scene.project.id, &scene.project.clips[0].id);
        let analysis = scene.engine.analyse_clip(project, clip, |_| {});
        assert_eq!(analysis.await, Ok(()));
        assert_eq!(images.load(Ordering::SeqCst), 0);
        assert_eq!(scene.engine.framing_preview(project, clip), Ok(None));
    }
}

#[tokio::test]
async fn an_analysis_that_is_impossible_is_explained() {
    let video = |output| generate_ramp(1.0, output);
    let broken = |_: &Image| Err("Vision est indisponible".to_owned());
    let (scene, _) = with_faces(false, video, (0.0, 0.5), broken).await;
    let (project, clip) = (&scene.project.id, &scene.project.clips[0].id);
    let source = &scene.project.source.path;
    let analyse = || scene.engine.analyse_clip(project, clip, |_| {});

    let failure = analyse().await;
    assert!(
        matches!(&failure, Err(GenerationError::AnalysisFailed { log }) if log.contains("Vision")),
        "{failure:?}"
    );
    std::fs::remove_file(source).unwrap();
    let path = source.clone();
    assert_eq!(
        analyse().await,
        Err(GenerationError::SourceNotFound { path })
    );
    let unknown = scene.engine.analyse_clip(project, "unknown", |_| {}).await;
    let error = ProjectError::ClipNotFound;
    assert_eq!(unknown, Err(GenerationError::Project { error }));
}

#[tokio::test]
async fn a_clip_removed_during_its_analysis_leaves_nothing() {
    let video = |output| generate_ramp(1.0, output);
    let (scene, _) = with_faces(false, video, (0.0, 0.5), centred_face).await;
    let (project, clip) = (&scene.project.id, &scene.project.clips[0].id);

    let result = scene
        .engine
        .analyse_clip(project, clip, |ratio| {
            if ratio == 1.0 {
                scene.engine.delete_clip(project, clip).unwrap();
            }
        })
        .await;

    assert_eq!(result, Err(GenerationError::AnalysisCancelled));
    let analyses = data_dir(&scene).join("analyses");
    assert!(!analyses.exists() || files(&analyses).is_empty());
}

#[tokio::test]
async fn an_analysis_stops_when_the_limits_or_the_source_change_but_not_the_title() {
    // Set while the source is replaced, which can take longer than the whole analysis.
    let replacing = Arc::new(AtomicBool::new(false));
    let held = replacing.clone();
    let faces = move |_: &Image| {
        std::thread::sleep(Duration::from_millis(20));
        let since = Instant::now();
        while held.load(Ordering::SeqCst) && since.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(vec![face(0.5, 0.3)])
    };
    let video = |output| generate_ramp(2.0, output);
    let (scene, images) = with_faces(false, video, (0.0, 0.5), faces).await;
    let (project, clip) = (&scene.project.id, &scene.project.clips[0].id);
    let engine = &scene.engine;
    let other = generate_ramp(2.0, scene.exports.with_file_name("other.mp4"));
    // Launches an analysis, and applies a change once it has begun.
    let analyse_during = async |change: &dyn Fn()| {
        let changed = std::cell::Cell::new(false);
        let on_progress = |ratio| {
            if ratio > 0.0 && !changed.replace(true) {
                change();
            }
        };
        engine.analyse_clip(project, clip, on_progress).await
    };
    let update = |title: &str, end: f64| {
        let draft = draft(title, 0.0, end);
        engine.update_clip(project, clip, draft).unwrap();
    };

    let result = analyse_during(&|| update("Autre", 0.5)).await;
    assert_eq!(result, Ok(()));
    update("Autre", 1.0);
    images.store(0, Ordering::SeqCst);
    let result = analyse_during(&|| update("Autre", 1.5)).await;
    assert_eq!(result, Err(GenerationError::AnalysisCancelled));
    assert!(images.load(Ordering::SeqCst) < 30);

    let started = tokio::sync::Notify::new();
    let analysis = engine.analyse_clip(project, clip, |ratio| {
        if ratio > 0.0 {
            replacing.store(true, Ordering::SeqCst);
            started.notify_one();
        }
    });
    let replace = async {
        started.notified().await;
        let replaced = engine.replace_source(project, &other).await;
        replacing.store(false, Ordering::SeqCst);
        replaced.unwrap();
    };
    let (result, ()) = tokio::join!(analysis, replace);
    assert_eq!(result, Err(GenerationError::AnalysisCancelled));
}
