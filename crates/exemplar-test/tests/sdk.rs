//! The SDK against the conformance goldens: every `expected.gen.rs` of a spec
//! that passes lint must compile against this crate, and scenarios built on
//! them behave as documented. (`lint-errors` duplicates an ID on purpose, so
//! its module defines a const twice; lint fails that spec first.)

mod booking {
    include!("../../../conformance/cases/booking/expected.gen.rs");
}
mod fmt_ids {
    include!("../../../conformance/cases/fmt-ids/expected.gen.rs");
}

use booking::pick::{PICK_LEAD_001, PICK_SEAT_001, PICK_SEAT_002};
use exemplar_test::{Runner, Steps, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};

// PICK-SEAT-001's steps, as a test writes them.
const GIVEN: &str = "the {time} slot tomorrow has {seats} seats and {active} active booking";
const WHEN: &str = "a parent books the {time} slot tomorrow";
const THEN: &str = "the booking is pending";
const AND: &str = "the {time} slot tomorrow has {left} seats left";
// PICK-LEAD-001's.
const LEAD_GIVEN: &str = "pickup hours on Mondays from {open} to {close} with {minutes}-minute slots";
const LEAD_AND_1: &str = "a lead time of {hours} hours";
const LEAD_AND_2: &str = "troop time now is {now} on {date}";
const LEAD_WHEN: &str = "the slots for {date} are listed";
const LEAD_THEN: &str = "the {slot} slot is {bookable}";

#[derive(Default)]
struct Slot {
    seats: i64,
    active: i64,
    status: &'static str,
}

fn seat_steps<'a>() -> Steps<'a, Slot> {
    Steps::new(Slot::default())
        .given(GIVEN, |w, s| {
            w.seats = s.int("seats");
            w.active = s.int("active");
        })
        .when(WHEN, |w, _| {
            w.status = if w.active < w.seats { "pending" } else { "refused" };
            w.active += 1;
        })
        .then(THEN, |w, s| s.assert_eq(w.status, "pending"))
        .and(AND, |w, s| s.assert_eq(w.seats - w.active, s.int("left")))
}

fn runner() -> Runner {
    Runner { results_dir: None, run_id: None }
}

fn error(r: &exemplar_test::CaseResult) -> &str {
    r.error.as_deref().unwrap_or("")
}

#[test]
fn every_golden_compiles_and_lists_its_examples() {
    assert_eq!(booking::pick::EXAMPLES.len(), 15);
    assert_eq!(fmt_ids::shop::EXAMPLES.iter().map(|e| e.id).collect::<Vec<_>>(), vec!["SHOP-TOTAL-007", "SHOP-008", "SHOP-009"]);
    assert_eq!(PICK_SEAT_001.steps[0].values, &[Value::Time("10:00"), Value::Number(2.0), Value::Number(1.0)]);
    assert_eq!(PICK_LEAD_001.rows.unwrap()[3].get("now"), Value::Time("16:01"));
}

#[test]
fn a_passing_scenario() {
    // Through a Runner, not scenario(): these tests write no results even when EXEMPLAR_RESULTS_DIR is set.
    runner().scenario(&PICK_SEAT_001, "6a8a", seat_steps());
    let p = catch_unwind(AssertUnwindSafe(|| runner().scenario(&PICK_SEAT_001, "0000", seat_steps()))).unwrap_err();
    assert!(p.downcast_ref::<String>().unwrap().starts_with("PICK-SEAT-001@0000: Booking the last seat\nSpecMismatch"));
}

#[test]
fn a_stale_pin_fails_and_keeps_the_pin_in_the_name() {
    let r = runner().run(&PICK_SEAT_001, "0000", seat_steps());
    assert_eq!(r.name, "PICK-SEAT-001@0000: Booking the last seat");
    assert!(error(&r).contains("pinned 0000, current 6a8a"), "{r:?}");
}

#[test]
fn steps_must_match_the_spec_in_order() {
    let wrong = Steps::new(()).given(GIVEN, |_, _| {}).then(THEN, |_, _| {});
    let r = runner().run(&PICK_SEAT_001, "6a8a", wrong);
    assert!(error(&r).contains("step 2 is \"When a parent books the 10:00 slot tomorrow\", so it needs .when(), not .then()"), "{r:?}");

    let short = Steps::new(()).given(GIVEN, |_, _| {}).when(WHEN, |_, _| {});
    let r = runner().run(&PICK_SEAT_001, "6a8a", short);
    assert!(error(&r).contains("2 step(s) have no code yet") && error(&r).contains("And the 10:00 slot tomorrow has 0 seats left"), "{r:?}");

    let long = seat_steps().and(AND, |_, s| s.assert(true, "x"));
    let r = runner().run(&PICK_SEAT_001, "6a8a", long);
    assert!(error(&r).contains(".and() has no matching step"), "{r:?}");
}

#[test]
fn an_outcome_step_must_assert() {
    let lazy = Steps::new(()).given(GIVEN, |_, _| {}).when(WHEN, |_, _| {}).then(THEN, |_, _| {}).and(AND, |_, s| s.assert(true, "x"));
    let r = runner().run(&PICK_SEAT_001, "6a8a", lazy);
    let e = error(&r);
    assert!(e.starts_with("THEN the booking is pending\n"), "{e}");
    assert!(e.contains("made no assertion"), "{e}");
    assert!(e.contains("  ok   WHEN a parent books") && e.contains("  FAIL THEN the booking is pending"), "{e}");
}

#[test]
fn a_failing_assertion_names_its_step() {
    let steps = Steps::new(Slot::default())
        .given(GIVEN, |w, s| w.seats = s.int(1))
        .when(WHEN, |_, _| {})
        .then(THEN, |_, s| s.assert_eq("refused", "pending"))
        .and(AND, |_, s| s.assert(true, "x"));
    let r = runner().run(&PICK_SEAT_001, "6a8a", steps);
    let e = error(&r);
    assert!(e.starts_with("THEN the booking is pending\nassertion `left == right` failed"), "{e}");
}

#[test]
fn step_facts_record_assertions_and_values_read() {
    // The And step's 0 is never read: the test hardcodes it. That is a fact for the gate
    // (`require_values_read`), not a test failure.
    let hardcoded = Steps::new(Slot::default())
        .given(GIVEN, |w, s| {
            w.seats = s.int(1);
            w.active = s.int(2);
        })
        .when(WHEN, |w, _| w.active += 1)
        .then(THEN, |_, s| s.assert(true, "pending"))
        .and(AND, |w, s| {
            s.assert_eq(w.seats - w.active, 0);
            s.assert(true, "twice");
        });
    let r = runner().run(&PICK_SEAT_001, "6a8a", hardcoded);
    assert!(r.error.is_none(), "{r:?}");
    let facts: Vec<(usize, bool, usize, usize, Vec<usize>)> =
        r.steps.iter().map(|s| (s.index, s.outcome_step, s.assertions, s.values, s.values_read.clone())).collect();
    assert_eq!(
        facts,
        vec![(0, false, 0, 3, vec![1, 2]), (1, false, 0, 1, vec![]), (2, true, 1, 0, vec![]), (3, true, 2, 2, vec![])]
    );
    assert_eq!(r.unread(), vec![(3, 0), (3, 1)]);
    assert!(r.steps.iter().all(|s| s.passed));

    // Reading them all leaves nothing unread; s.values() reads every value.
    let honest = Steps::new(Slot::default())
        .given(GIVEN, |w, s| {
            w.seats = s.int(1);
            w.active = s.int(2);
        })
        .when(WHEN, |w, _| w.active += 1)
        .then(THEN, |_, s| s.assert(true, "pending"))
        .and(AND, |w, s| {
            let _slot = s.time(0);
            s.assert_eq(w.seats - w.active, s.int(1))
        });
    assert_eq!(runner().run(&PICK_SEAT_001, "6a8a", honest).unread(), vec![]);
    let all = Steps::new(())
        .given(GIVEN, |_, _| {})
        .when(WHEN, |_, _| {})
        .then(THEN, |_, s| s.assert(true, "x"))
        .and(AND, |_, s| s.assert(s.values().len() == 2, "two values"));
    assert_eq!(runner().run(&PICK_SEAT_001, "6a8a", all).unread(), vec![]);

    // A failing step is the last one reported.
    let failing = Steps::new(()).given(GIVEN, |_, _| {}).when(WHEN, |_, _| panic!("boom")).then(THEN, |_, _| {}).and(AND, |_, _| {});
    let r = runner().run(&PICK_SEAT_001, "6a8a", failing);
    assert_eq!(r.steps.iter().map(|s| s.passed).collect::<Vec<_>>(), vec![true, false]);
}

#[test]
fn wrong_value_types_say_what_they_are() {
    let steps = Steps::new(())
        .given(GIVEN, |_, s| {
            s.str(0);
        })
        .when(WHEN, |_, _| {})
        .then(THEN, |_, s| s.assert(true, "x"))
        .and(AND, |_, s| s.assert(true, "x"));
    let r = runner().run(&PICK_SEAT_001, "6a8a", steps);
    assert!(error(&r).contains("value 0 of \"Given the 10:00 slot tomorrow has 2 seats and 1 active booking\" is a time, not a string"), "{r:?}");
}

#[test]
fn rows_run_every_row_and_name_each_case() {
    let rs = runner().run_rows(
        &PICK_LEAD_001,
        "07b5",
        |row| {
            Steps::new(())
                .given(LEAD_GIVEN, |_, _| {})
                .and(LEAD_AND_1, |_, _| {})
                .and(LEAD_AND_2, |_, _| {})
                .when(LEAD_WHEN, |_, _| {})
                .then(LEAD_THEN, move |_, s| s.assert_eq(row.str("bookable"), if row.id == "b" { "nope" } else { row.str("bookable") }))
        },
    );
    let names: Vec<&str> = rs.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "PICK-LEAD-001a@07b5: A 2-hour lead time on Monday 2026-03-02 (row a)",
            "PICK-LEAD-001b@07b5: A 2-hour lead time on Monday 2026-03-02 (row b)",
            "PICK-LEAD-001c@07b5: A 2-hour lead time on Monday 2026-03-02 (row c)",
            "PICK-LEAD-001d@07b5: A 2-hour lead time on Monday 2026-03-02 (row d)",
        ]
    );
    let failed: Vec<bool> = rs.iter().map(|r| r.error.is_some()).collect();
    assert_eq!(failed, vec![false, true, false, false]);

    // scenario_rows panics with every failing row.
    let p = catch_unwind(AssertUnwindSafe(|| {
        runner().scenario_rows(&PICK_LEAD_001, "07b5", |_| Steps::new(()).given(LEAD_GIVEN, |_, _| {}).and(LEAD_AND_1, |_, _| {}).and(LEAD_AND_2, |_, _| {}).when(LEAD_WHEN, |_, _| {}).then(LEAD_THEN, |_, _| {}))
    }))
    .unwrap_err();
    let msg = p.downcast_ref::<String>().unwrap();
    assert!(msg.starts_with("4 of 4 row(s) failed"), "{msg}");
}

#[test]
fn single_and_table_examples_need_the_right_function() {
    let r = runner().run(&PICK_LEAD_001, "07b5", Steps::new(()));
    assert!(error(&r).contains("use scenario_rows()"), "{r:?}");
    let rs = runner().run_rows(&PICK_SEAT_002, "f47e", |_| Steps::new(()));
    assert!(error(&rs[0]).contains("use scenario()"), "{rs:?}");
}

#[test]
fn records_carry_the_case_the_test_file_and_step_facts() {
    let dir = std::env::temp_dir().join(format!("exemplar-test-results-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let pid = std::process::id();
    let r = Runner { results_dir: Some(dir.clone()), run_id: Some("run-1".into()) };
    // A record already there under this process's name (a process that exited, whose ID was reused) is kept.
    std::fs::create_dir_all(&dir).unwrap();
    let taken = format!("crates_exemplar-test_tests_sdk_rs--PICK-SEAT-002--{pid}.jsonl");
    std::fs::write(dir.join(&taken), "earlier\n").unwrap();
    r.run(&PICK_SEAT_001, "6a8a", seat_steps());
    r.run(&PICK_SEAT_002, "f47e", Steps::new(()));
    // A second test claiming the same case in the same file gets its own file.
    r.run(&PICK_SEAT_001, "6a8a", seat_steps());
    let mut files: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    files.sort();
    // The file is this one, from #[track_caller]; the process ID keeps other test binaries from overwriting it.
    assert_eq!(
        files,
        vec![
            format!("crates_exemplar-test_tests_sdk_rs--PICK-SEAT-001--{pid}.jsonl"),
            format!("crates_exemplar-test_tests_sdk_rs--PICK-SEAT-001--{pid}~2.jsonl"),
            format!("crates_exemplar-test_tests_sdk_rs--PICK-SEAT-002--{pid}.2.jsonl"),
            taken.clone(),
        ]
    );
    assert_eq!(std::fs::read_to_string(dir.join(&taken)).unwrap(), "earlier\n");
    let pass = std::fs::read_to_string(dir.join(&files[0])).unwrap();
    assert_eq!(pass.lines().count(), 1, "{pass}");
    assert!(pass.starts_with("{\"version\":1,\"run\":\"run-1\",\"sdk\":\"exemplar-test "), "{pass}");
    assert!(pass.contains("\"case\":\"PICK-SEAT-001\",\"example\":\"PICK-SEAT-001\",\"row\":null,\"pin\":\"6a8a\",\"title\":\"Booking the last seat\",\"file\":\"crates/exemplar-test/tests/sdk.rs\",\"outcome\":\"passed\",\"message\":\"\""), "{pass}");
    assert!(pass.contains("{\"index\":3,\"keyword\":\"And\",\"outcome\":\"passed\",\"outcome_step\":true,\"assertions\":1,\"values\":2,\"values_read\":[1]}"), "{pass}");
    let fail = std::fs::read_to_string(dir.join(&files[2])).unwrap();
    assert!(fail.contains("\"outcome\":\"failed\",\"message\":\"SpecMismatch: 3 step(s) have no code yet:\\n  Given the 10:00"), "{fail}");
    assert!(fail.contains("\"steps\":[]"), "{fail}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rows_report_the_callers_file_too() {
    let dir = std::env::temp_dir().join(format!("exemplar-test-rows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let r = Runner { results_dir: Some(dir.clone()), run_id: None };
    r.run_rows(&PICK_LEAD_001, "07b5", |_| Steps::new(()));
    let files: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(files.len(), 4);
    for f in &files {
        let text = std::fs::read_to_string(dir.join(f)).unwrap();
        assert!(text.contains("\"file\":\"crates/exemplar-test/tests/sdk.rs\""), "{text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn step_text_must_match_the_spec() {
    let reworded = Steps::new(()).given("the {time} slot today has {seats} seats and {active} active booking", |_, _| {});
    let r = runner().run(&PICK_SEAT_001, "6a8a", reworded);
    let e = error(&r);
    assert!(e.starts_with("SpecMismatch: step 1 is \"Given the 10:00 slot tomorrow has 2 seats and 1 active booking\""), "{e}");
    assert!(e.contains("its words differ from the spec"), "{e}");
    assert!(e.contains("\"the {?} slot tomorrow has {?} seats and {?} active booking\""), "{e}");

    // Every value is named: the spec's literal where a value goes does not match.
    let literal = Steps::new(()).given("the 10:00 slot tomorrow has 2 seats and 1 active booking", |_, _| {});
    assert!(error(&runner().run(&PICK_SEAT_001, "6a8a", literal)).contains("words differ"));

    let twice = Steps::new(()).given("the {t} slot tomorrow has {t} seats and {active} active booking", |_, _| {});
    assert!(error(&runner().run(&PICK_SEAT_001, "6a8a", twice)).contains("{t} is used twice"));

    let not_a_name = Steps::new(()).given("the {a b} slot tomorrow has {seats} seats and {active} active booking", |_, _| {});
    assert!(error(&runner().run(&PICK_SEAT_001, "6a8a", not_a_name)).contains("{a b} is not a name"));
}

#[test]
fn values_by_name_read_their_slot() {
    let steps = Steps::new(())
        .given(GIVEN, |_, s| assert_eq!((s.time("time"), s.int("seats")), ("10:00", 2)))
        .when(WHEN, |_, _| {})
        .then(THEN, |_, s| s.assert(true, "x"))
        .and(AND, |_, s| s.assert_eq(s.int("left"), 0));
    let r = runner().run(&PICK_SEAT_001, "6a8a", steps);
    assert!(r.error.is_none(), "{r:?}");
    assert_eq!(r.steps.iter().map(|s| s.values_read.clone()).collect::<Vec<_>>(), vec![vec![0, 1], vec![], vec![], vec![1]]);

    let unknown = Steps::new(())
        .given(GIVEN, |_, s| {
            s.int("boxes");
        })
        .when(WHEN, |_, _| {})
        .then(THEN, |_, s| s.assert(true, "x"))
        .and(AND, |_, s| s.assert(true, "x"));
    let e = error(&runner().run(&PICK_SEAT_001, "6a8a", unknown)).to_string();
    assert!(e.contains("has no {boxes} (it names: {time}, {seats}, {active})"), "{e}");
}

#[test]
fn an_outline_placeholder_is_a_slot_holding_the_rows_cell() {
    let rs = runner().run_rows(&PICK_LEAD_001, "07b5", |row| {
        Steps::new(())
            .given(LEAD_GIVEN, |_, s| assert_eq!(s.int("minutes"), 60))
            .and(LEAD_AND_1, |_, _| {})
            .and(LEAD_AND_2, move |_, s| assert_eq!(s.time("now"), row.str("now")))
            .when(LEAD_WHEN, |_, _| {})
            // `bookable` is a bare word, not a typed value: it reads as text and holds no values.
            .then(LEAD_THEN, move |_, s| s.assert_eq(s.str("bookable"), row.str("bookable")))
    });
    assert!(rs.iter().all(|r| r.error.is_none()), "{rs:?}");
    assert_eq!(rs[0].steps[4].values_read, Vec::<usize>::new());
    assert_eq!(rs[0].steps[2].values_read, vec![0]);
}
