use super::super::tests::{Driven, lap};
use super::*;
use crate::engineer::Severity;

/// A folder of this test's own, gone when it is.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ac-journal-{name}-{}-{:x}",
            std::process::id(),
            fresh_id()
        ));
        Self(dir)
    }

    fn store(&self) -> Store {
        Store::in_dir(self.0.clone())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const NOON: i64 = 1_766_491_200;

fn at(unix: i64) -> Stamp {
    Stamp {
        unix,
        offset_min: 0,
    }
}

fn a_lap(number: i32, ms: i32) -> LapData {
    LapData {
        lap_number: number,
        lap_time_ms: ms,
        valid: true,
        ..Default::default()
    }
}

fn drive<'a>(laps: &'a [LapData], car: &'a str) -> Drive<'a> {
    Drive {
        whose: Whose::Driver,
        game: "acc",
        car,
        circuit: "x",
        layout: "",
        measured: Capabilities::default(),
        laps,
        findings: &[],
    }
}

/// Drive `times` in one sitting, a lap at a time, from `start`.
fn sitting(keeper: &mut Keeper, car: &str, times: &[i32], start: i64) {
    let mut laps = Vec::new();
    let mut now = start;
    for (n, ms) in times.iter().enumerate() {
        now += *ms as i64 / 1000;
        laps.push(a_lap(n as i32 + 1, *ms));
        assert!(
            keeper
                .lap_finished(&drive(&laps, car), at(now))
                .expect("written")
        );
    }
}

fn only_page(store: &Store) -> PathBuf {
    let names = store.names();
    assert_eq!(names.len(), 1);
    store.dir.join(&names[0].1)
}

#[test]
fn a_session_outlives_the_program_and_every_lap_of_it_is_already_there() {
    let scratch = Scratch::new("outlives");
    let mut keeper = Keeper::new(scratch.store());
    let mut laps = Vec::new();
    for n in 1..=4 {
        laps.push(a_lap(n, 90_000 + n * 100));
        keeper
            .lap_finished(&drive(&laps, "a"), at(NOON + 91 * n as i64))
            .expect("written");
        // Whatever happens next, this much is safe.
        let kept = scratch.store().read();
        assert_eq!(kept.entries.len(), 1);
        assert_eq!(kept.entries[0].session.laps, n as usize);
    }
    drop(keeper);
    let kept = scratch.store().read();
    let session = &kept.entries[0].session;
    assert_eq!(session.best_ms, Some(90_100));
    assert_eq!(session.started.unix, NOON + 91 - 90);
    assert_eq!(session.ended.unix, NOON + 91 * 4);
}

#[test]
fn a_friend_and_the_demo_are_never_written_down() {
    let scratch = Scratch::new("whose");
    let mut keeper = Keeper::new(scratch.store());
    let laps = [a_lap(1, 90_000)];
    for whose in [Whose::Watched, Whose::Demo] {
        let wrote = keeper
            .lap_finished(
                &Drive {
                    whose,
                    ..drive(&laps, "a")
                },
                at(NOON),
            )
            .expect("nothing to go wrong");
        assert!(!wrote);
    }
    assert!(!scratch.store().dir().exists());
}

/// A front end's list can still hold the laps of the last car.
#[test]
fn another_car_is_another_page_with_only_its_own_laps() {
    let scratch = Scratch::new("cars");
    let mut keeper = Keeper::new(scratch.store());
    let mut laps = vec![a_lap(1, 90_000)];
    keeper
        .lap_finished(&drive(&laps, "a"), at(NOON))
        .expect("written");
    laps.push(a_lap(2, 80_000));
    keeper
        .lap_finished(&drive(&laps, "b"), at(NOON + 100))
        .expect("written");

    let kept = scratch.store().read();
    let seen: Vec<_> = kept
        .entries
        .iter()
        .map(|entry| (entry.session.car.as_str(), entry.session.best_ms))
        .collect();
    assert_eq!(seen, [("b", Some(80_000)), ("a", Some(90_000))]);
    assert!(kept.entries.iter().all(|entry| entry.session.laps == 1));
}

#[test]
fn a_long_pause_is_a_new_session_and_a_short_one_is_not() {
    let scratch = Scratch::new("pause");
    let mut keeper = Keeper::new(scratch.store());
    let laps = [a_lap(1, 90_000), a_lap(2, 91_000), a_lap(3, 92_000)];
    for (many, when) in [(1, 0), (2, 1_800), (3, 1_800 + 3_700)] {
        keeper
            .lap_finished(&drive(&laps[..many], "a"), at(NOON + when))
            .expect("written");
    }
    let laps: Vec<usize> = scratch
        .store()
        .read()
        .entries
        .iter()
        .map(|entry| entry.session.laps)
        .collect();
    assert_eq!(laps, [1, 2]);
}

#[test]
fn one_damaged_page_costs_one_page() {
    let scratch = Scratch::new("damage");
    let store = scratch.store();
    let mut keeper = Keeper::new(store.clone());
    for (n, car) in ["a", "b", "c", "d"].iter().enumerate() {
        sitting(
            &mut keeper,
            car,
            &[90_000 + n as i32],
            NOON + n as i64 * 100,
        );
    }
    let names = store.names();
    let whole = std::fs::read(store.dir.join(&names[0].1)).expect("read");
    std::fs::write(store.dir.join(&names[0].1), &whole[..whole.len() / 2]).expect("cut short");
    std::fs::write(store.dir.join(&names[1].1), [0xff, 0, 0x9f]).expect("not text");
    std::fs::write(
        store.dir.join(&names[2].1),
        vec![b' '; MAX_BYTES as usize + 10],
    )
    .expect("far too big");

    let kept = store.read();
    assert_eq!(kept.damaged, 3);
    assert_eq!(kept.entries.len(), 1);
    assert_eq!(kept.entries[0].session.car, "a");
    // And none of them was taken away.
    assert_eq!(store.names().len(), 4);
    // The next session still comes after all of them.
    sitting(&mut keeper, "e", &[90_000], NOON);
    assert_eq!(store.read().entries[0].session.car, "e");
}

#[test]
fn an_older_page_opens_and_a_newer_one_is_left_alone() {
    let scratch = Scratch::new("versions");
    let store = scratch.store();
    std::fs::create_dir_all(store.dir()).expect("made");
    let write = |seq: u64, text: &str| {
        std::fs::write(store.dir.join(file_name(seq, seq)), text).expect("written")
    };
    // The least a page can be, and a cause nobody has invented yet.
    write(
        1,
        r#"{"game":"acc","car":"a","circuit":"x","started":{"unix":5},
            "corners":[{"number":1,"apex":0.2,"direction":"Left","laps":4,"lost_ms":90,
            "cause":{"what":"telepathy"}}],"something_new":[1,2]}"#,
    );
    write(2, r#"{"version":99,"game":["not","a","string"]}"#);

    let kept = store.read();
    assert_eq!((kept.damaged, kept.newer), (0, 1));
    let session = &kept.entries[0].session;
    assert_eq!((session.best_ms, session.typical_ms), (None, None));
    assert_eq!(
        session.corners[0].cause.map(|cause| cause.what),
        Some(super::super::What::Unnamed)
    );
}

#[test]
fn a_page_somebody_wrote_by_hand_cannot_do_harm() {
    let scratch = Scratch::new("hostile");
    let store = scratch.store();
    std::fs::create_dir_all(store.dir()).expect("made");
    let page = serde_json::json!({
        "game": "acc", "car": "c".repeat(5_000), "circuit": "x\n# y", "layout": "../../etc",
        "started": {"unix": i64::MAX, "offset_min": i32::MIN},
        "laps": usize::MAX, "racing_laps": usize::MAX,
        "best_ms": -5, "typical_ms": i32::MAX, "spread_ms": i32::MIN,
        "times": vec![serde_json::json!({"ms": 1}); 3_000],
        "fuel_per_lap": 1e30,
        "corners": [{"number": 1, "apex": 7.5, "direction": "Left", "laps": 1, "lost_ms": i32::MAX}],
    });
    std::fs::write(store.dir.join(file_name(1, 1)), page.to_string()).expect("written");
    let kept = store.read();
    let session = &kept.entries[0].session;
    assert_eq!(session.car.chars().count(), super::super::MAX_TEXT);
    assert_eq!(session.circuit, "x # y");
    assert_eq!((session.best_ms, session.typical_ms), (None, None));
    assert_eq!(session.fuel_per_lap, None);
    assert!(session.times.is_empty() && session.corners.is_empty());
    for ru in [false, true] {
        super::super::plan::read(&kept, &session.place(), ru);
        super::super::export::markdown(&kept, &session.place(), ru);
    }
}

#[test]
fn the_oldest_session_goes_first_and_the_clock_has_no_say() {
    let scratch = Scratch::new("bounded");
    let store = scratch.store();
    let mut keeper = Keeper::new(store.clone());
    // The first is dated in the future; by date it would be the last to go.
    sitting(&mut keeper, "first", &[90_000], NOON + 10_000_000);
    sitting(&mut keeper, "second", &[90_000], NOON);
    let page = std::fs::read(store.dir.join(&store.names()[0].1)).expect("read");
    for seq in 3..=MAX_SESSIONS as u64 {
        std::fs::write(store.dir.join(file_name(seq, seq)), &page).expect("filled");
    }
    // Dated in 1970.
    sitting(&mut keeper, "tonight", &[90_000], 100);
    assert_eq!(store.names().len(), MAX_SESSIONS);
    let names = store.names();
    let newest = read_page(&store.dir.join(&names[0].1)).ok();
    assert_eq!(newest.map(|page| page.car), Some("tonight".into()));
    assert_eq!(names.last().map(|(seq, _)| *seq), Some(2));
}

#[test]
fn a_clock_set_back_neither_splits_a_session_nor_ends_it_before_it_began() {
    let scratch = Scratch::new("backwards");
    let mut keeper = Keeper::new(scratch.store());
    let laps = [a_lap(1, 90_000), a_lap(2, 91_000)];
    keeper
        .lap_finished(&drive(&laps[..1], "a"), at(NOON))
        .expect("written");
    keeper
        .lap_finished(&drive(&laps, "a"), at(NOON - 7_200))
        .expect("written");
    let kept = scratch.store().read();
    assert_eq!(kept.entries.len(), 1);
    let session = &kept.entries[0].session;
    assert_eq!(session.laps, 2);
    assert!(session.ended.unix >= session.started.unix);
}

/// The window and the terminal, open together over one game.
#[test]
fn two_copies_of_the_program_keep_one_session_between_them() {
    let scratch = Scratch::new("copies");
    let store = scratch.store();
    let times: Vec<i32> = (0..12).map(|n| 90_000 + n * 37).collect();
    std::thread::scope(|scope| {
        for (joined, late) in [(0, 0), (3, 1)] {
            let (store, times) = (store.clone(), &times);
            scope.spawn(move || {
                let mut keeper = Keeper::new(store);
                sitting(
                    &mut keeper,
                    "a",
                    &times[joined..],
                    NOON + late + joined as i64 * 90,
                );
            });
        }
    });
    assert_eq!(store.names().len(), 2, "each wrote its own file");

    let kept = store.read();
    assert_eq!((kept.entries.len(), kept.damaged), (1, 0));
    assert_eq!(kept.entries[0].session.laps, 12, "the fuller of the two");
    // Deleting it deletes it, rather than uncovering the other copy.
    store.delete(&kept.entries[0]).expect("deleted");
    assert_eq!(store.read(), Journal::default());
}

/// A clock put back an hour lays the second evening over the first.
#[test]
fn two_sessions_at_the_same_time_with_other_laps_are_two() {
    let scratch = Scratch::new("overlap");
    let mut keeper = Keeper::new(scratch.store());
    sitting(&mut keeper, "a", &[90_000, 90_100, 90_200], NOON);
    keeper.close();
    sitting(&mut keeper, "a", &[91_000, 91_100, 90_200], NOON);
    assert_eq!(scratch.store().read().entries.len(), 2);
}

#[test]
fn deleting_takes_the_one_and_leaves_everything_that_is_not_ours() {
    let scratch = Scratch::new("delete");
    let store = scratch.store();
    let mut keeper = Keeper::new(store.clone());
    sitting(&mut keeper, "a", &[90_000], NOON);
    sitting(&mut keeper, "b", &[90_000], NOON + 100);
    let notes = store.dir().join("my notes.json");
    std::fs::write(&notes, "keep me").expect("written");

    let kept = store.read();
    assert_eq!(kept.damaged, 0, "a file that is not a page is not damage");
    store.delete(&kept.entries[0]).expect("deleted");
    assert_eq!(store.read().entries[0].session.car, "a");
    assert_eq!(store.delete_all().expect("deleted"), 1);
    assert_eq!(store.read(), Journal::default());
    assert!(notes.exists());

    let mut elsewhere = kept.entries[1].clone();
    elsewhere.file = "../../config.json".into();
    assert!(store.delete(&elsewhere).is_err());
}

/// Deleted from the screen in the middle of a drive: what was deleted stays
/// deleted, and the driving goes on being kept.
#[test]
fn what_was_deleted_does_not_come_back_with_the_next_lap() {
    let scratch = Scratch::new("deleted");
    let mut keeper = Keeper::new(scratch.store());
    let laps = [a_lap(1, 90_000), a_lap(2, 91_000), a_lap(3, 92_000)];
    keeper
        .lap_finished(&drive(&laps[..2], "a"), at(NOON))
        .expect("written");
    scratch.store().delete_all().expect("deleted");
    keeper
        .lap_finished(&drive(&laps, "a"), at(NOON + 92))
        .expect("written");
    let kept = scratch.store().read();
    assert_eq!(kept.entries.len(), 1);
    assert_eq!(kept.entries[0].session.times.len(), 1);
    assert_eq!(kept.entries[0].session.best_ms, Some(92_000));
}

#[test]
fn a_folder_that_cannot_be_written_is_said_and_not_a_crash() {
    let scratch = Scratch::new("blocked");
    std::fs::create_dir_all(&scratch.0).expect("made");
    std::fs::write(scratch.0.join("journal"), "a file where the folder goes").expect("written");
    let mut keeper = Keeper::new(scratch.store());
    let laps = [a_lap(1, 90_000)];
    assert!(keeper.lap_finished(&drive(&laps, "a"), at(NOON)).is_err());
    assert_eq!(scratch.store().read(), Journal::default());
}

/// What was said once is not what the session was about, and the coach's
/// lesson is not about the car.
#[test]
fn only_the_findings_that_stood_are_kept() {
    let scratch = Scratch::new("findings");
    let mut keeper = Keeper::new(scratch.store());
    let finding = |component: &str, category: &str| Recommendation {
        component: component.into(),
        category: category.into(),
        severity: Severity::Warning,
        ..Default::default()
    };
    let mut laps = Vec::new();
    for n in 0..4 {
        laps.push(a_lap(n, 90_000));
        let mut findings = vec![
            finding("Brakes", "Setup"),
            finding("T5", crate::coach::Focus::CATEGORY),
        ];
        if n == 0 {
            findings.push(finding("Tyres", "Setup"));
        }
        keeper
            .lap_finished(
                &Drive {
                    findings: &findings,
                    ..drive(&laps, "a")
                },
                at(NOON + n as i64 * 90),
            )
            .expect("written");
    }
    let kept = scratch.store().read();
    let said: Vec<&str> = kept.entries[0]
        .session
        .findings
        .iter()
        .map(|said| said.component.as_str())
        .collect();
    assert_eq!(said, ["Brakes"]);
    assert!(only_page(&scratch.store()).exists());
}

/// A real page with real corners comes back as it went, and is small.
#[test]
fn a_whole_page_survives_the_disk() {
    let scratch = Scratch::new("round-trip");
    let mut keeper = Keeper::new(scratch.store());
    let laps: Vec<LapData> = (0..6)
        .map(|n| {
            let early = Driven {
                early_m: n as f32 * 3.0,
                ..Default::default()
            };
            lap(n, [early, Driven::default(), Driven::default()])
        })
        .collect();
    keeper
        .lap_finished(&drive(&laps[..1], "a"), at(NOON))
        .expect("written");
    keeper
        .lap_finished(&drive(&laps, "a"), at(NOON + 90))
        .expect("written");
    let kept = scratch.store().read();
    let place = kept.entries[0].session.place();
    let written = summarise(&place, &laps, Capabilities::default()).expect("timed");
    assert_eq!(kept.entries[0].session.corners, written.corners);
    assert_eq!(written.corners.len(), 3);
    let size = std::fs::metadata(only_page(&scratch.store()))
        .expect("there")
        .len();
    assert!(size < 4_000, "{size} bytes");
}
