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

/// Moves the beginning of the passage that is there to another time.
fn move_change(scene: &Scene, from: f64, to: f64) -> Project {
    let clip = &scene.project.clips[0].id;
    let engine = &scene.engine;
    engine
        .move_framing_change(&scene.project.id, clip, from, to)
        .unwrap()
}

/// The first image of each framing, which may go over the cuts of the video.
fn changes(scene: &Scene) -> Vec<usize> {
    let passages = passages(scene);
    let passages = passages.iter().filter(|passage| !passage.continues);
    let starts = passages.map(|passage| passage.start * 30.0);
    starts.map(|image| image.round() as usize).collect()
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

#[tokio::test]
async fn a_change_that_moves_makes_a_passage_longer_and_the_next_one_shorter() {
    let scene = analysed(conversation).await;
    let before = passages(&scene);
    let last = changes(&scene)[2];

    move_change(&scene, before[1].start, 2.8);

    assert_eq!(changes(&scene), [0, 84, last]);
    let expected = [(0, 0.25), (84, 0.75), (last, 0.25)];
    assert_shown(&all_shown(&scene), &expected);
    assert_eq!(passages(&scene)[2].zones, before[2].zones);
    let exported = centres(&scene.generate(0).await.unwrap().path);
    assert_eq!(exported.len(), 180);
    assert_shown(&exported, &expected);
}

#[tokio::test]
async fn the_preview_tells_where_each_passage_can_begin() {
    let scene = analysed(conversation).await;
    let passages = passages(&scene);
    let [_, second, third] = &changes(&scene)[..] else {
        panic!("{passages:?}");
    };

    // Nothing comes before the first one, and each one can be seen.
    let ranges: Vec<_> = passages.iter().map(|passage| passage.start_range).collect();
    let time = |image: usize| image as f64 / 30.0;
    let expected = [
        None,
        Some((0.2, time(third - 6))),
        Some((time(second + 6), 5.8)),
    ];
    assert_eq!(ranges, expected);

    // Beyond these limits, the change stops there.
    move_change(&scene, passages[1].start, 60.0);
    assert_eq!(changes(&scene), [0, third - 6, *third]);
    let expected = [(0, 0.25), (third - 6, 0.75), (*third, 0.25)];
    assert_shown(&all_shown(&scene), &expected);
    move_change(&scene, time(third - 6), -60.0);
    assert_eq!(changes(&scene), [0, 6, *third]);
    let expected = [(0, 0.25), (6, 0.75), (*third, 0.25)];
    assert_shown(&all_shown(&scene), &expected);
}

#[tokio::test]
async fn a_change_that_comes_back_leaves_no_trace() {
    let scene = analysed(conversation).await;
    let before = passages(&scene);
    let project = scene.engine.last_project();
    for to in [2.8, 1.3] {
        move_change(&scene, before[1].start, to);
        assert_ne!(scene.engine.last_project(), project);

        move_change(&scene, to, before[1].start);

        assert_eq!(scene.engine.last_project(), project);
        assert_eq!(passages(&scene), before);
    }
}

#[tokio::test]
async fn a_corrected_passage_keeps_its_choice_when_its_limits_move() {
    let scene = analysed(conversation).await;
    let before = passages(&scene);
    let position = CorrectedView::Position { position: 0.5 };
    correct(&scene, (before[1].start, before[1].end), position);
    let limits = |project: &Project| -> Vec<(u32, u32, CorrectedView)> {
        let corrections = project.clips[0].framing.corrections.iter();
        let image = |time: f64| (time * 30.0).round() as u32;
        corrections
            .map(|c| (image(c.start), image(c.end), c.shown))
            .collect()
    };

    // It becomes longer on both sides, then shorter.
    move_change(&scene, before[1].start, 1.2);
    let project = move_change(&scene, before[1].end, 4.8);
    assert_eq!(limits(&project), [(36, 144, position)]);
    assert_shown(&all_shown(&scene), &[(0, 0.25), (36, 0.5), (144, 0.25)]);

    move_change(&scene, 1.2, 2.6);
    move_change(&scene, 4.8, 3.6);
    assert_shown(&all_shown(&scene), &[(0, 0.25), (78, 0.5), (108, 0.25)]);
}

/// A clip of 6 seconds whose image changes after 3 seconds, where the person goes from a side to
/// the other, if `stays`, or goes away.
async fn two_shots(stays: bool) -> Scene {
    let video = |output| {
        let video = format!(
            "-f lavfi -i color=s=640x360:r=25:d=6 -vf {RAMP},negate=enable='gte(t,2.99)' \
             -c:v libx264 -preset ultrafast -pix_fmt yuv420p"
        );
        generate(&video, output)
    };
    let faces = move |image: &Image| {
        Ok(if image.time < 2.99 {
            vec![speaker(0.25, 0.3, image.time, true)]
        } else if stays {
            vec![speaker(0.75, 0.3, image.time, true)]
        } else {
            vec![]
        })
    };
    let (scene, _) = with_faces(false, video, (0.0, 6.0), faces).await;
    analyse(&scene).await;
    assert_eq!(changes(&scene), [0, 90]);
    scene
}

#[tokio::test]
async fn a_corrected_passage_can_go_over_a_cut_of_the_video() {
    let scene = two_shots(true).await;
    let position = CorrectedView::Position { position: 0.5 };
    let project = correct(&scene, (0.0, 3.0), position);

    move_change(&scene, 3.0, 4.0);
    // A single change, where the framing changes.
    assert_eq!(changes(&scene), [0, 120]);
    assert_shown(&all_shown(&scene), &[(0, 0.5), (120, 0.75)]);
    scene.generate(0).await.unwrap();

    assert_eq!(move_change(&scene, 4.0, 3.0).clips, project.clips);
}

#[tokio::test]
async fn an_automatic_passage_that_goes_over_a_cut_shows_someone_if_possible() {
    let scene = two_shots(true).await;
    let project = scene.engine.last_project();
    for (to, change) in [(4.0, 120), (2.0, 60)] {
        move_change(&scene, 3.0, to);
        assert_eq!(changes(&scene), [0, change]);
        assert_shown(&all_shown(&scene), &[(0, 0.25), (90, 0.75)]);

        move_change(&scene, to, 3.0);
        assert_eq!(scene.engine.last_project(), project);
    }

    // Otherwise, the zone stays where it was. The manual position comes next.
    let scene = two_shots(false).await;
    move_change(&scene, 3.0, 4.0);
    assert_eq!(changes(&scene), [0, 120]);
    assert_shown(&all_shown(&scene), &[(0, 0.25), (120, 0.5)]);

    // Even when nothing is left of the shot where it comes from.
    move_change(&scene, 4.0, 2.0);
    assert_eq!(changes(&scene), [0, 60]);
    assert_shown(&all_shown(&scene), &[(0, 0.25), (60, 0.5)]);
}

#[tokio::test]
async fn a_change_that_makes_no_sense_changes_nothing() {
    let scene = analysed(conversation).await;
    let project = scene.engine.last_project();
    let start = passages(&scene)[1].start;
    let times = [
        // No passage begins there.
        (0.0, 1.0),
        (3.0, 2.0),
        (-5.0, 2.0),
        (1e300, 2.0),
        (f64::NAN, 2.0),
        // Not a time.
        (start, f64::NAN),
        (start, f64::INFINITY),
        (start, start),
    ];
    for (from, to) in times {
        move_change(&scene, from, to);
        assert_eq!(scene.engine.last_project(), project, "{from} {to}");
    }

    // In manual, then without any analysis.
    let manual = set_mode(&scene, &ids(&scene), FramingMode::Manual);
    assert_eq!(move_change(&scene, start, 2.8), manual);
    set_mode(&scene, &ids(&scene), FramingMode::Automatic);
    std::fs::remove_dir_all(data_dir(&scene).join("analyses")).unwrap();
    let engine = open_engine(&data_dir(&scene));
    let clip = &scene.project.clips[0].id;
    let unchanged = engine.move_framing_change(&scene.project.id, clip, start, 2.8);
    assert_eq!(Some(unchanged.unwrap()), project.unwrap());
    let unknown = engine.move_framing_change(&scene.project.id, "inconnu", start, 2.8);
    assert!(unknown.is_err());
}

#[tokio::test]
async fn a_moved_change_survives_a_restart_and_another_analysis() {
    let scene = analysed(conversation).await;
    let start = passages(&scene)[1].start;
    move_change(&scene, start, 2.8);
    let moved = passages(&scene);

    std::fs::remove_dir_all(data_dir(&scene).join("analyses")).unwrap();
    analyse(&scene).await;
    assert_eq!(passages(&scene), moved);

    let reopened = open_engine(&data_dir(&scene));
    let project = reopened.last_project().unwrap().unwrap();
    let clip = &project.clips[0].id;
    let preview = reopened.framing_preview(&project.id, clip).unwrap();
    assert_eq!(preview.unwrap().passages, moved);

    // The whole passage goes back to the analysis.
    cancel(&scene, 0.0);
    assert_eq!(passages(&scene)[1].start, start);
}

#[tokio::test]
async fn a_split_screen_that_lasts_longer_keeps_its_two_people() {
    let video = |output| generate_ramp(6.0, output);
    // The one on the right is only there at first.
    let faces = |image: &Image| {
        let mut faces = vec![speaker(0.25, 0.3, image.time, true)];
        if image.time < 3.0 {
            faces.push(speaker(0.75, 0.3, image.time, false));
        }
        Ok(faces)
    };
    let (scene, _) = with_faces(true, video, (0.0, 6.0), faces).await;
    analyse(&scene).await;
    let before = passages(&scene);
    let (split, full) = (FramingLayout::Split, FramingLayout::Full);
    let layouts = |passages: &[FramingPassage]| -> Vec<_> {
        passages.iter().map(|passage| passage.layout).collect()
    };
    assert_eq!(layouts(&before), [split, full]);

    move_change(&scene, before[1].start, 4.0);

    let after = passages(&scene);
    assert_eq!(layouts(&after), [split, full]);
    assert_eq!(changes(&scene), [0, 120]);
    for (zone, other) in after[0].zones.iter().zip(&before[0].zones) {
        assert_eq!(zone.corners.len(), 120);
        assert_close(zone.corners[119].0, other.corners[0].0);
    }

    // The other way round.
    move_change(&scene, 4.0, 1.5);
    let after = passages(&scene);
    assert_eq!(
        (layouts(&after), changes(&scene)),
        (vec![split, full], vec![0, 45])
    );
    assert_shown(&shown(&after[1]), &[(0, 0.25)]);
}

/// Whatever the moves are, only the change that moves is at another place, and each passage
/// keeps what it shows.
#[tokio::test]
async fn many_moves_in_a_row_never_touch_the_other_changes() {
    let scene = analysed(conversation).await;
    // Five passages: the first and the last ones are automatic.
    let position = |position| CorrectedView::Position { position };
    correct(&scene, (2.4, 3.6), position(0.5));
    let views = |scene: &Scene| -> Vec<i32> {
        let passages = passages(scene);
        let middles = passages.iter().map(|passage| shown(passage)[5]);
        middles.map(|x| (x * 20.0).round() as i32).collect()
    };
    let expected = views(&scene);
    move_at_random(&scene, |starts| {
        assert_eq!(views(&scene), expected, "{starts:?}");
    });

    // Over a cut of the video, next to which a change stops exactly on it.
    let scene = two_shots(true).await;
    correct(&scene, (1.0, 2.0), position(0.4));
    correct(&scene, (4.0, 5.0), position(0.6));
    move_at_random(&scene, |_| {});
}

/// Moves the changes of a clip of 6 seconds, and checks where they are each time.
fn move_at_random(scene: &Scene, check: impl Fn(&[usize])) {
    let cut = passages(scene).iter().any(|passage| passage.start == 3.0);
    let mut starts = changes(scene);
    assert!(starts.len() >= 3, "{starts:?}");
    let mut random = 7_u32;
    for _ in 0..60 {
        random = random.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let index = 1 + (random >> 16) as usize % (starts.len() - 1);
        let to = (random >> 8) as usize % 200;
        // There may be no room left around it.
        let Some((first, last)) = framing_at(scene, starts[index]).start_range else {
            continue;
        };
        let [first, last] = [first, last].map(|time| (time * 30.0).round() as usize);

        move_change(scene, starts[index] as f64 / 30.0, to as f64 / 30.0);

        starts[index] = match to.clamp(first, last) {
            89..=91 if cut && (first..=last).contains(&90) => 90,
            to => to,
        };
        assert_eq!(changes(scene), starts);
        check(&starts);
    }
}

fn framing_at(scene: &Scene, start: usize) -> FramingPassage {
    let mut passages = passages(scene).into_iter();
    let found = passages.find(|passage| (passage.start * 30.0).round() as usize == start);
    found.unwrap()
}

#[tokio::test]
async fn a_passage_goes_back_to_the_analysis_without_moving() {
    let scene = analysed(conversation).await;
    let untouched = scene.engine.last_project();
    let reset = |start: f64| {
        let clip = &scene.project.clips[0].id;
        let engine = &scene.engine;
        engine
            .reset_framing(&scene.project.id, clip, start)
            .unwrap()
    };
    let position = CorrectedView::Position { position: 0.5 };
    let (start, end) = (passages(&scene)[1].start, passages(&scene)[1].end);

    correct(&scene, (start, end), position);
    reset(start);
    assert_eq!(scene.engine.last_project(), untouched);
    // Nothing to reset, or nothing there.
    for time in [start, 0.0, 2.9, f64::NAN] {
        reset(time);
        assert_eq!(scene.engine.last_project(), untouched, "{time}");
    }

    // Longer, then too short for the analysis alone.
    for to in [1.2, end - 0.3] {
        let from = passages(&scene)[1].start;
        move_change(&scene, from, to);
        let moved = passages(&scene);
        correct(&scene, (moved[1].start, moved[1].end), position);

        reset(moved[1].start);

        assert_eq!(changes(&scene).len(), 3, "{to}");
        assert_eq!(passages(&scene)[1].start, moved[1].start);
        assert_close(shown(&passages(&scene)[1])[4], 0.75);
    }

    // In the middle of a passage, its limits stay, even when another change moves.
    let scene = analysed(|image| vec![speaker(0.25, 0.3, image.time, true)]).await;
    correct(&scene, (2.0, 4.0), position);
    let clip = &scene.project.clips[0].id;
    let id = &scene.project.id;
    scene.engine.reset_framing(id, clip, 2.0).unwrap();
    assert_eq!(changes(&scene), [0, 60, 120]);
    assert_shown(&all_shown(&scene), &[(0, 0.25)]);
    move_change(&scene, 4.0, 5.0);
    assert_eq!(changes(&scene), [0, 60, 150]);
    move_change(&scene, 2.0, 1.0);
    assert_eq!(changes(&scene), [0, 30, 150]);

    // A correction over several passages gives all of them back.
    let scene = analysed(conversation).await;
    let before = passages(&scene);
    correct(&scene, (0.0, 6.0), position);
    let clip = &scene.project.clips[0].id;
    let id = &scene.project.id;
    scene.engine.reset_framing(id, clip, 0.0).unwrap();
    assert_eq!(passages(&scene), before);
}
