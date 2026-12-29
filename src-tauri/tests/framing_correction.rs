//! Tests de la correction du cadrage d'un passage, écrits à travers la façade du moteur, avec
//! le vrai FFmpeg et des visages simulés. La luminosité des sources indique la position dans
//! l'image : celle d'un export dit donc quelle zone il montre.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use clippy_lib::engine::{
    CorrectedView, Face, FramingCorrection, FramingLayout, FramingMode, FramingPassage, Image,
    MovingZone, Project,
};
use common::faces::{
    RAMP, assert_close, centres, data_dir, face, generate_ramp, set_mode, speaker, with_faces,
};
use common::{Scene, draft, export, generate, ids, jobs, manual, open_engine};

/// The person on the left speaks, then the one on the right from 2 to 4 seconds, then the one
/// on the left again.
fn conversation(image: &Image) -> Vec<Face> {
    let right = (2.0..4.0).contains(&image.time);
    vec![
        speaker(0.25, 0.3, image.time, !right),
        speaker(0.75, 0.3, image.time, right),
    ]
}

/// A clip of 6 seconds that is already analysed.
async fn analysed(faces: impl Fn(&Image) -> Vec<Face> + Send + Sync + 'static) -> Scene {
    let video = |output| generate_ramp(8.0, output);
    let faces = move |image: &Image| Ok(faces(image));
    let (scene, _) = with_faces(false, video, (0.0, 6.0), faces).await;
    analyse(&scene).await;
    scene
}

async fn analyse(scene: &Scene) {
    let clip = &scene.project.clips[0].id;
    let analysis = scene.engine.analyse_clip(&scene.project.id, clip, |_| {});
    analysis.await.unwrap();
}

fn passages(scene: &Scene) -> Vec<FramingPassage> {
    let clip = &scene.project.clips[0].id;
    let preview = scene.engine.framing_preview(&scene.project.id, clip);
    preview.unwrap().unwrap().passages
}

fn correct(scene: &Scene, (start, end): (f64, f64), shown: CorrectedView) -> Project {
    let correction = FramingCorrection { start, end, shown };
    let clip = &scene.project.clips[0].id;
    let engine = &scene.engine;
    engine
        .correct_framing(&scene.project.id, clip, correction)
        .unwrap()
}

fn cancel(scene: &Scene, start: f64) -> Project {
    let clip = &scene.project.clips[0].id;
    let engine = &scene.engine;
    engine
        .cancel_correction(&scene.project.id, clip, start)
        .unwrap()
}

/// Someone whose face is centred at `x` at this time.
fn person(time: f64, x: f64) -> CorrectedView {
    CorrectedView::Person { time, x, y: 0.45 }
}

/// The middle of the zone in each image of a passage in full screen.
fn shown(passage: &FramingPassage) -> Vec<f64> {
    let [zone] = &passage.zones[..] else {
        panic!("{passage:?}");
    };
    let corners = zone.corners.iter();
    corners.map(|(left, _)| left + zone.width / 2.0).collect()
}

/// The middle of the zone in each image of the clip.
fn all_shown(scene: &Scene) -> Vec<f64> {
    passages(scene).iter().flat_map(shown).collect()
}

/// Checks that each image shows the zone that begins last before it: `(first image, centre)`.
#[track_caller]
fn assert_shown(centres: &[f64], expected: &[(usize, f64)]) {
    for (image, centre) in centres.iter().enumerate() {
        let current = expected.iter().rfind(|(first, _)| *first <= image);
        let (_, expected) = current.unwrap();
        assert!(
            (centre - expected).abs() < 0.015,
            "{centre} au lieu de {expected} à l'image {image}"
        );
    }
}

#[tokio::test]
async fn a_passage_shows_another_person_and_the_rest_of_the_clip_does_not_change() {
    let scene = analysed(conversation).await;
    let before = passages(&scene);
    assert_eq!(before.len(), 3);
    assert_close(shown(&before[1])[10], 0.75);

    correct(&scene, (before[1].start, before[1].end), person(3.0, 0.25));

    let after = passages(&scene);
    assert_eq!(after.len(), 3);
    assert_eq!((&after[0], &after[2]), (&before[0], &before[2]));
    assert_eq!(
        (after[1].start, after[1].end),
        (before[1].start, before[1].end)
    );
    assert_shown(&all_shown(&scene), &[(0, 0.25)]);
    let exported = centres(&scene.generate(0).await.unwrap().path);
    assert_eq!(exported.len(), 180);
    assert_shown(&exported, &[(0, 0.25)]);
}

#[tokio::test]
async fn a_passage_shows_a_fixed_position_or_a_split_screen() {
    let scene = analysed(conversation).await;
    let before = passages(&scene);
    let middle = (before[1].start, before[1].end);
    assert!(before.iter().all(|passage| passage.can_split));

    // Beyond the edge of the image, the zone stops there.
    correct(&scene, middle, CorrectedView::Position { position: 1.5 });
    let after = passages(&scene);
    assert_eq!((&after[0], &after[2]), (&before[0], &before[2]));
    let [first, last] = [before[1].start, before[1].end].map(|time| (time * 30.0).round() as usize);
    let edge = 1.0 - 202.5 / 640.0 / 2.0;
    let expected = [(0, 0.25), (first, edge), (last, 0.25)];
    assert_shown(&all_shown(&scene), &expected);
    assert_shown(&centres(&scene.generate(0).await.unwrap().path), &expected);

    // It takes the place of the previous one.
    let project = correct(&scene, middle, CorrectedView::Split);
    assert_eq!(project.clips[0].framing.corrections.len(), 1);
    let after = passages(&scene);
    assert_eq!((&after[0], &after[2]), (&before[0], &before[2]));
    assert_eq!(after[1].layout, FramingLayout::Split);
    let [top, bottom] = &after[1].zones[..] else {
        panic!("{:?}", after[1]);
    };
    let holds = |zone: &MovingZone, x: f64| {
        let mut corners = zone.corners.iter();
        corners.all(|(left, _)| (*left..left + zone.width).contains(&x))
    };
    assert!(holds(top, 0.25) && !holds(top, 0.75));
    assert!(holds(bottom, 0.75) && !holds(bottom, 0.25));
    assert_eq!(top.corners.len(), last - first);
}

#[tokio::test]
async fn a_cancelled_correction_gives_back_the_automatic_result() {
    let scene = analysed(conversation).await;
    let before = passages(&scene);
    let project = scene.engine.last_project();
    for passage in &before[..2] {
        let limits = (passage.start, passage.end);
        correct(&scene, limits, CorrectedView::Position { position: 0.5 });
    }

    cancel(&scene, before[0].start);
    let after = passages(&scene);
    assert_eq!(after[0], before[0]);
    assert_close(shown(&after[1])[0], 0.5);
    let correction = after[1].correction.as_ref().unwrap();
    assert_eq!(correction.start, before[1].start);

    cancel(&scene, before[1].start);
    assert_eq!(passages(&scene), before);
    assert_eq!(scene.engine.last_project(), project);
    // There is nothing left to cancel.
    cancel(&scene, before[1].start);
    assert_eq!(scene.engine.last_project(), project);
}

#[tokio::test]
async fn a_correction_survives_a_restart_and_another_analysis() {
    let video = |output| generate_ramp(6.0, output);
    // The other analysis finds the same people in another order.
    let reversed = Arc::new(AtomicBool::new(false));
    let order = reversed.clone();
    let faces = move |image: &Image| {
        let mut faces = conversation(image);
        if order.load(Ordering::SeqCst) {
            faces.reverse();
        }
        Ok(faces)
    };
    let (scene, images) = with_faces(false, video, (0.0, 6.0), faces).await;
    analyse(&scene).await;
    let middle = &passages(&scene)[1];
    correct(&scene, (middle.start, middle.end), person(3.0, 0.25));
    let corrected = passages(&scene);
    // The choice does not ask for another analysis.
    assert_eq!(images.load(Ordering::SeqCst), 180);

    let reopened = open_engine(&data_dir(&scene));
    let project = reopened.last_project().unwrap().unwrap();
    let clip = &project.clips[0].id;
    let preview = reopened.framing_preview(&project.id, clip).unwrap();
    assert_eq!(preview.unwrap().passages, corrected);

    std::fs::remove_dir_all(data_dir(&scene).join("analyses")).unwrap();
    reversed.store(true, Ordering::SeqCst);
    analyse(&scene).await;
    assert_eq!(images.load(Ordering::SeqCst), 360);
    assert_eq!(passages(&scene), corrected);
}

#[tokio::test]
async fn a_correction_can_be_shorter_than_a_second() {
    let scene = analysed(|image| vec![speaker(0.25, 0.3, image.time, true)]).await;
    let position = CorrectedView::Position { position: 0.5 };
    correct(&scene, (2.0, 2.2), position);
    assert_shown(&all_shown(&scene), &[(0, 0.25), (60, 0.5), (66, 0.25)]);
}

#[tokio::test]
async fn a_correction_takes_the_rest_of_a_passage_when_it_is_too_short_to_be_seen() {
    let scene = analysed(conversation).await;
    let before = passages(&scene);
    let (start, end) = (before[1].start, before[1].end);

    // As when the analysis no longer changes the person at the same time.
    correct(&scene, (start + 0.5, end - 0.5), person(3.0, 0.25));

    assert_eq!(passages(&scene).len(), 3);
    assert_shown(&all_shown(&scene), &[(0, 0.25)]);
}

#[tokio::test]
async fn what_is_outside_the_clip_has_no_effect_but_is_kept() {
    // The simulated faces only know the time in the clip.
    let start = Arc::new(AtomicU32::new(0));
    let clip_start = start.clone();
    let scene = analysed(move |image| {
        let time = image.time + f64::from(clip_start.load(Ordering::SeqCst));
        conversation(&Image { time, ..*image })
    })
    .await;
    let clip = &scene.project.clips[0].id;
    let update = |start, end| {
        let draft = draft("Le but", start, end);
        let id = &scene.project.id;
        scene.engine.update_clip(id, clip, draft).unwrap()
    };
    let before = passages(&scene);
    let middle = (before[1].start, before[1].end);
    let project = correct(&scene, middle, person(middle.0, 0.25));
    let corrected = passages(&scene);

    // It begins during the correction, after the time where the person was chosen.
    let changed = update(3.0, 6.0);
    start.store(3, Ordering::SeqCst);
    assert_eq!(changed.clips[0].framing, project.clips[0].framing);
    analyse(&scene).await;
    assert_shown(&all_shown(&scene), &[(0, 0.25)]);
    assert!(passages(&scene)[0].correction.is_some());

    // It ends before the correction.
    update(0.0, 1.5);
    start.store(0, Ordering::SeqCst);
    analyse(&scene).await;
    let after = passages(&scene);
    assert!(after.iter().all(|passage| passage.correction.is_none()));

    let changed = update(0.0, 6.0);
    assert_eq!(changed.clips[0].framing, project.clips[0].framing);
    analyse(&scene).await;
    assert_eq!(passages(&scene), corrected);
}

/// The times of the images of the export change with the start of the clip. A cut that is not
/// exactly on one of them can then move by one image, compared with a correction.
#[tokio::test]
async fn a_correction_leaves_no_trace_of_another_framing_when_the_limits_change() {
    for cut in [2.96, 3.04] {
        // The brightness grows to the right, then to the left.
        let video = |output| {
            let reversed = cut - 0.01;
            let video = format!(
                "-f lavfi -i color=s=640x360:r=25:d=6 -vf {RAMP},negate=enable='gte(t,{reversed})' \
                 -c:v libx264 -preset ultrafast -pix_fmt yuv420p"
            );
            generate(&video, output)
        };
        let faces = |image: &Image| {
            Ok(vec![
                speaker(0.25, 0.3, image.time, true),
                speaker(0.75, 0.3, image.time, false),
            ])
        };
        let (scene, _) = with_faces(false, video, (0.0, 6.0), faces).await;
        analyse(&scene).await;
        let before = passages(&scene);
        let [_, second] = &before[..] else {
            panic!("{before:?}");
        };
        correct(&scene, (second.start, 6.0), person(4.0, 0.75));
        let (id, clip) = (&scene.project.id, &scene.project.clips[0].id);

        for start in [0.013, 0.017, 0.023] {
            let limits = draft("Le but", start, 5.9);
            scene.engine.update_clip(id, clip, limits).unwrap();
            analyse(&scene).await;

            let after = passages(&scene);

            let corrected: Vec<_> = after.iter().map(|p| p.correction.is_some()).collect();
            assert_eq!(corrected, [false, true], "{cut} {start}");
            // Exactly on the cut.
            let change = after[0].zones[0].corners.len();
            let expected = ((cut - start) * 30.0).round() as usize;
            assert_eq!(change, expected, "{cut} {start}");
            assert_shown(&all_shown(&scene), &[(0, 0.25), (change, 0.75)]);
        }
    }
}

#[tokio::test]
async fn what_is_not_possible_leaves_the_automatic_result() {
    let scene = analysed(|image| {
        let alone = speaker(0.25, 0.3, image.time, true);
        if image.time < 3.0 {
            vec![alone]
        } else {
            vec![]
        }
    })
    .await;
    let before = passages(&scene);
    assert!(before.iter().all(|passage| !passage.can_split));

    correct(&scene, (0.0, 6.0), CorrectedView::Split);

    let after = passages(&scene);
    assert_eq!(after[0].zones, before[0].zones);
    // It can still be cancelled.
    assert!(after[0].correction.is_some() && !after[0].corrected);
}

#[tokio::test]
async fn a_passage_in_split_screen_shows_a_single_person() {
    let video = |output| generate_ramp(4.0, output);
    let faces = |image: &Image| Ok(conversation(image));
    let (scene, _) = with_faces(true, video, (0.0, 4.0), faces).await;
    analyse(&scene).await;
    let before = passages(&scene);
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].layout, FramingLayout::Split);

    correct(&scene, (1.0, 3.0), person(2.0, 0.75));

    let after = passages(&scene);
    let layouts: Vec<_> = after.iter().map(|passage| passage.layout).collect();
    let (split, full) = (FramingLayout::Split, FramingLayout::Full);
    assert_eq!(layouts, [split, full, split]);
    let corrected: Vec<_> = after.iter().map(|passage| passage.corrected).collect();
    assert_eq!(corrected, [false, true, false]);
    assert_shown(&shown(&after[1]), &[(0, 0.75)]);
    // The two halves do not move in the rest of the clip.
    for half in [0, 1] {
        let [zone, first, last] = [&before[0], &after[0], &after[2]].map(|p| &p.zones[half]);
        assert_eq!(first.corners[..], zone.corners[..30]);
        assert_eq!(last.corners[..], zone.corners[90..]);
    }
}

#[tokio::test]
async fn a_correction_takes_the_place_of_the_others_where_they_overlap() {
    let scene = analysed(|image| vec![speaker(0.25, 0.3, image.time, true)]).await;
    let at = |position| CorrectedView::Position { position };
    correct(&scene, (1.0, 5.0), at(0.2));
    let project = correct(&scene, (2.0, 3.0), at(0.8));

    let limits = |project: &Project| -> Vec<(f64, f64, CorrectedView)> {
        let corrections = project.clips[0].framing.corrections.iter();
        corrections.map(|c| (c.start, c.end, c.shown)).collect()
    };
    let expected = [
        (1.0, 2.0, at(0.2)),
        (2.0, 3.0, at(0.8)),
        (3.0, 5.0, at(0.2)),
    ];
    assert_eq!(limits(&project), expected);
    assert_eq!(limits(&correct(&scene, (4.0, 4.0), at(0.5))), expected);
}

#[tokio::test]
async fn an_export_keeps_the_corrections_of_its_launch() {
    let scene = analysed(conversation).await;
    scene.generate(0).await.unwrap();
    let up_to_date = |project: &Project| jobs(&scene)[0].clip == project.clips[0];

    // The difference tells that the export is out of date.
    let project = correct(&scene, (2.0, 4.0), person(3.0, 0.25));
    export(&jobs(&scene)[0]);
    assert!(!up_to_date(&project));
    assert!(up_to_date(&cancel(&scene, 2.0)));

    correct(&scene, (2.0, 4.0), person(3.0, 0.25));
    scene.generate(0).await.unwrap();
    let engine = open_engine(&data_dir(&scene));
    let project = engine.last_project().unwrap().unwrap();
    assert_eq!(engine.jobs().borrow()[0].clip, project.clips[0]);
}

#[tokio::test]
async fn the_corrections_stay_with_their_clip_when_its_framing_changes() {
    let scene = analysed(conversation).await;
    let project = correct(&scene, (2.0, 4.0), person(3.0, 0.25));
    let corrections = &project.clips[0].framing.corrections;
    let id = &scene.project.id;

    let project = set_mode(&scene, &ids(&scene), FramingMode::Manual);
    assert_eq!(&project.clips[0].framing.corrections, corrections);
    let position = manual(0.1);
    let project = scene
        .engine
        .set_framing(id, &ids(&scene), position)
        .unwrap();
    assert_eq!(&project.clips[0].framing.corrections, corrections);
    // Without any effect in manual.
    let exported = centres(&scene.generate(0).await.unwrap().path);
    assert_shown(&exported, &[(0, 0.158 + 0.1 * (1.0 - 0.316))]);

    set_mode(&scene, &ids(&scene), FramingMode::Automatic);
    assert!(
        passages(&scene)
            .iter()
            .any(|passage| passage.correction.is_some())
    );
}

#[tokio::test]
async fn the_people_who_can_be_chosen_are_known() {
    // The second one arrives after two seconds.
    let scene = analysed(|image| {
        let mut faces = vec![speaker(0.25, 0.3, image.time, true)];
        if image.time >= 2.0 {
            faces.push(face(0.75, 0.2));
        }
        faces
    })
    .await;
    let clip = &scene.project.clips[0].id;
    let preview = scene.engine.framing_preview(&scene.project.id, clip);
    let people = preview.unwrap().unwrap().people;

    let presences: Vec<_> = people
        .iter()
        .map(|person| (person.first_image, person.faces.len()))
        .collect();
    assert_eq!(presences, [(0, 180), (60, 120)]);
    let [left, top, width, height] = people[1].faces[0];
    assert_close(left + width / 2.0, 0.75);
    assert_eq!((top, height), (0.3, 0.2));
}
