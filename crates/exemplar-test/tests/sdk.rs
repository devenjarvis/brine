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

#[derive(Default)]
struct Slot {
    seats: i64,
    active: i64,
    status: &'static str,
}

fn seat_steps<'a>() -> Steps<'a, Slot> {
    Steps::new(Slot::default())
        .given(|w, s| {
            w.seats = s.int(1);
            w.active = s.int(2);
        })
        .when(|w, _| {
            w.status = if w.active < w.seats { "pending" } else { "refused" };
            w.active += 1;
        })
        .then(|w, s| s.assert_eq(w.status, "pending"))
        .and(|w, s| s.assert_eq(w.seats - w.active, s.int(1)))
}

fn runner() -> Runner {
    Runner { junit_dir: None, strict_values: false }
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
    // Through a Runner, not scenario(): these tests write no results even when EXEMPLAR_JUNIT_DIR is set.
    runner().scenario(&PICK_SEAT_001, "6a8a", seat_steps());
    let p = catch_unwind(AssertUnwindSafe(|| runner().scenario(&PICK_SEAT_001, "0000", seat_steps()))).unwrap_err();
    assert!(p.downcast_ref::<String>().unwrap().starts_with("PICK-SEAT-001@0000: Booking the last seat\nSpecMismatch"));
}

#[test]
fn a_stale_pin_fails_and_keeps_the_pin_in_the_name() {
    let r = runner().run(&PICK_SEAT_001, "0000", seat_steps(), file!());
    assert_eq!(r.name, "PICK-SEAT-001@0000: Booking the last seat");
    assert!(error(&r).contains("pinned 0000, current 6a8a"), "{r:?}");
}

#[test]
fn steps_must_match_the_spec_in_order() {
    let wrong = Steps::new(()).given(|_, _| {}).then(|_, _| {});
    let r = runner().run(&PICK_SEAT_001, "6a8a", wrong, file!());
    assert!(error(&r).contains("step 2 is \"When a parent books the 10:00 slot tomorrow\", so it needs .when(), not .then()"), "{r:?}");

    let short = Steps::new(()).given(|_, _| {}).when(|_, _| {});
    let r = runner().run(&PICK_SEAT_001, "6a8a", short, file!());
    assert!(error(&r).contains("2 step(s) have no code yet") && error(&r).contains("And the 10:00 slot tomorrow has 0 seats left"), "{r:?}");

    let long = seat_steps().and(|_, s| s.assert(true, "x"));
    let r = runner().run(&PICK_SEAT_001, "6a8a", long, file!());
    assert!(error(&r).contains(".and() has no matching step"), "{r:?}");
}

#[test]
fn an_outcome_step_must_assert() {
    let lazy = Steps::new(()).given(|_, _| {}).when(|_, _| {}).then(|_, _| {}).and(|_, s| s.assert(true, "x"));
    let r = runner().run(&PICK_SEAT_001, "6a8a", lazy, file!());
    let e = error(&r);
    assert!(e.starts_with("THEN the booking is pending\n"), "{e}");
    assert!(e.contains("made no assertion"), "{e}");
    assert!(e.contains("  ok   WHEN a parent books") && e.contains("  FAIL THEN the booking is pending"), "{e}");
}

#[test]
fn a_failing_assertion_names_its_step() {
    let steps = Steps::new(Slot::default())
        .given(|w, s| w.seats = s.int(1))
        .when(|_, _| {})
        .then(|_, s| s.assert_eq("refused", "pending"))
        .and(|_, s| s.assert(true, "x"));
    let r = runner().run(&PICK_SEAT_001, "6a8a", steps, file!());
    let e = error(&r);
    assert!(e.starts_with("THEN the booking is pending\nassertion `left == right` failed"), "{e}");
}

#[test]
fn unread_outcome_values_are_noted_and_fail_when_strict() {
    // The And step's 0 is never read: the test hardcodes it.
    let hardcoded = || {
        Steps::new(Slot::default())
            .given(|w, s| {
                w.seats = s.int(1);
                w.active = s.int(2);
            })
            .when(|w, _| w.active += 1)
            .then(|_, s| s.assert(true, "pending"))
            .and(|w, s| s.assert_eq(w.seats - w.active, 0))
    };
    let r = runner().run(&PICK_SEAT_001, "6a8a", hardcoded(), file!());
    assert!(r.error.is_none(), "{r:?}");
    assert_eq!(r.unread, vec!["AND the 10:00 slot tomorrow has 0 seats left: value 0 (Time(\"10:00\"))", "AND the 10:00 slot tomorrow has 0 seats left: value 1 (Number(0.0))"]);

    let strict = Runner { junit_dir: None, strict_values: true };
    let r = strict.run(&PICK_SEAT_001, "6a8a", hardcoded(), file!());
    assert!(error(&r).contains("never read value 0 (Time(\"10:00\")), value 1 (Number(0.0))"), "{r:?}");

    // Reading them all passes strict mode.
    let honest = Steps::new(Slot::default())
        .given(|w, s| {
            w.seats = s.int(1);
            w.active = s.int(2);
        })
        .when(|w, _| w.active += 1)
        .then(|_, s| s.assert(true, "pending"))
        .and(|w, s| {
            let _slot = s.time(0);
            s.assert_eq(w.seats - w.active, s.int(1))
        });
    assert!(strict.run(&PICK_SEAT_001, "6a8a", honest, file!()).error.is_none());
}

#[test]
fn wrong_value_types_say_what_they_are() {
    let steps = Steps::new(())
        .given(|_, s| {
            s.str(0);
        })
        .when(|_, _| {})
        .then(|_, s| s.assert(true, "x"))
        .and(|_, s| s.assert(true, "x"));
    let r = runner().run(&PICK_SEAT_001, "6a8a", steps, file!());
    assert!(error(&r).contains("value 0 of \"Given the 10:00 slot tomorrow has 2 seats and 1 active booking\" is a time, not a string"), "{r:?}");
}

#[test]
fn rows_run_every_row_and_name_each_case() {
    let rs = runner().run_rows(
        &PICK_LEAD_001,
        "07b5",
        |row| {
            Steps::new(())
                .given(|_, _| {})
                .and(|_, _| {})
                .and(|_, _| {})
                .when(|_, _| {})
                .then(move |_, s| s.assert_eq(row.str("bookable"), if row.id == "b" { "nope" } else { row.str("bookable") }))
        },
        file!(),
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
        runner().scenario_rows(&PICK_LEAD_001, "07b5", |_| Steps::new(()).given(|_, _| {}).and(|_, _| {}).and(|_, _| {}).when(|_, _| {}).then(|_, _| {}))
    }))
    .unwrap_err();
    let msg = p.downcast_ref::<String>().unwrap();
    assert!(msg.starts_with("4 of 4 row(s) failed"), "{msg}");
}

#[test]
fn single_and_table_examples_need_the_right_function() {
    let r = runner().run(&PICK_LEAD_001, "07b5", Steps::new(()), file!());
    assert!(error(&r).contains("use scenario_rows()"), "{r:?}");
    let rs = runner().run_rows(&PICK_SEAT_002, "f47e", |_| Steps::new(()), file!());
    assert!(error(&rs[0]).contains("use scenario()"), "{rs:?}");
}

#[test]
fn junit_files_carry_the_case_name_and_test_file() {
    let dir = std::env::temp_dir().join(format!("exemplar-test-junit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let r = Runner { junit_dir: Some(dir.clone()), strict_values: false };
    r.run(&PICK_SEAT_001, "6a8a", seat_steps(), "crates/x/tests/seat.rs");
    r.run(&PICK_SEAT_002, "f47e", Steps::new(()), "crates/x/tests/seat.rs");
    let mut files: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    files.sort();
    assert_eq!(files, vec!["crates_x_tests_seat_rs--PICK-SEAT-001.xml", "crates_x_tests_seat_rs--PICK-SEAT-002.xml"]);
    let pass = std::fs::read_to_string(dir.join(&files[0])).unwrap();
    assert!(pass.contains("<testcase name=\"PICK-SEAT-001@6a8a: Booking the last seat\" classname=\"crates/x/tests/seat.rs\" file=\"crates/x/tests/seat.rs\""), "{pass}");
    assert!(!pass.contains("<failure"), "{pass}");
    let fail = std::fs::read_to_string(dir.join(&files[1])).unwrap();
    assert!(fail.contains("<failure message=\"SpecMismatch: 3 step(s) have no code yet:\">"), "{fail}");
    let _ = std::fs::remove_dir_all(&dir);
}
