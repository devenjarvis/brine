//! specs/values.feature: typed values in step text, through `exemplar-test`.
//!
//! Each Then states its expectation as a value list ("money 600; number 2.5"),
//! which this file reads with its own few lines, so the reader under test
//! never produces the expected side.

use exemplar_core::values::{extract, Value};
use exemplar_test::{scenario, scenario_rows, Step, Steps};

include!("../../../specs/values.gen.rs");

#[derive(Default)]
struct Reading {
    text: String,
    read: Vec<Value>,
}

/// One read value in value-list form: `number 2.5`, `money 600`, `string Pat`.
fn listed(v: &Value) -> String {
    match v {
        Value::String(s) => format!("string {s}"),
        Value::Money(c) => format!("money {c}"),
        Value::Date(d) => format!("date {d}"),
        Value::Time(t) => format!("time {t}"),
        Value::Number(n) => format!("number {n}"),
    }
}

/// `"a; b"` -> `["a", "b"]`; `""` -> `[]`.
fn value_list(s: &str) -> Vec<String> {
    if s.is_empty() {
        vec![]
    } else {
        s.split("; ").map(String::from).collect()
    }
}

fn read(r: &mut Reading, _: &Step) {
    r.read = extract(&r.text);
}

fn they_are(r: &mut Reading, s: &Step) {
    let actual: Vec<String> = r.read.iter().map(listed).collect();
    s.assert_eq(actual, value_list(s.str("values")));
}

/// The shared outline: `Given the step text <text>`, `When its values are read`, `Then they are <values>`.
fn outline<'a>() -> Steps<'a, Reading> {
    Steps::new(Reading::default())
        .given("the step text {text}", |r, s| r.text = s.str("text").to_string())
        .when("its values are read", read)
        .then("they are {values}", they_are)
}

/// VAL-ORDER-001: Values of each kind, in order
#[test]
fn val_order_001() {
    scenario_rows(&val::VAL_ORDER_001, "63d6", |_| outline());
}

/// VAL-MONEY-001: Money amounts in cents
#[test]
fn val_money_001() {
    scenario_rows(&val::VAL_MONEY_001, "61f2", |_| outline());
}

/// VAL-HYPHEN-001: Hyphens and minus signs
#[test]
fn val_hyphen_001() {
    scenario_rows(&val::VAL_HYPHEN_001, "5d0a", |_| outline());
}

/// VAL-COMMA-001: Commas in numbers
#[test]
fn val_comma_001() {
    scenario_rows(&val::VAL_COMMA_001, "427e", |_| outline());
}

/// VAL-QUOTE-001: A quoted name with a time in it
#[test]
fn val_quote_001() {
    scenario(
        &val::VAL_QUOTE_001,
        "3501",
        Steps::new(Reading::default())
            .given("the step text after the colon: a parent named {name} pays {amount}", |r, s| {
                // The text is the step's own words after the colon; its values are the step's, unused here.
                let (_, after) = s.text().split_once(": ").expect("the step names its text after a colon");
                r.text = after.to_string();
            })
            .when("its values are read", read)
            .then("they are {values}", they_are),
    );
}
