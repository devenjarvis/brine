//! Resolved examples: IDs, hashes, typed values, and table rows expanded into
//! concrete steps. Everything the generator, checklist and gate share.

use crate::hash::{example_full_hash, example_hash};
use crate::model::*;
use crate::values::{self, Value};
use regex::Regex;
use serde::Serialize;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedStep {
    pub keyword: &'static str,
    pub text: String,
    pub values: Vec<Value>,
    /// The step's words with a `{}` for each slot: each typed value written in the step, and
    /// each `<placeholder>` of a Scenario Outline. A test writes the same words, naming each
    /// slot (`{time}`), and the SDKs check that they match. The same for every row of an outline.
    pub pattern: String,
    /// One per `{}` in `pattern`, in order.
    pub slots: Vec<Slot>,
}

/// What a `{name}` in a test's step text reads.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Slot {
    /// The typed value written there; for a placeholder, its row's cell (typed when the whole
    /// cell is one typed value, else the cell's text).
    pub value: Value,
    /// Indexes (into `values`) of the typed values inside the slot: reading the slot reads them.
    pub reads: Vec<usize>,
}

/// A step's text split into fixed words and slots.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Piece {
    Text(String),
    /// A typed value written in the step: its literal text and value.
    Literal(String, Value),
    /// A `<column>` placeholder.
    Placeholder(String),
}

/// Stands in for a placeholder while typed values are found, so `"<name>"` or `$<amount>` is not
/// read as a value of its own. A private-use character: never in spec text, never a word character.
const SENTINEL: char = '\u{E000}';

pub(crate) fn pieces(text: &str) -> Vec<Piece> {
    let mut columns = vec![];
    let masked = placeholder_re()
        .replace_all(text, |c: &regex::Captures| {
            columns.push(c[1].to_string());
            SENTINEL.to_string()
        })
        .into_owned();
    let literals: Vec<_> =
        values::extract_spans(&masked).into_iter().filter(|(r, _)| !masked[r.clone()].contains(SENTINEL)).collect();
    let mut out = vec![];
    let mut columns = columns.into_iter();
    let mut words = String::new();
    let mut lits = literals.into_iter().peekable();
    let mut i = 0;
    while i < masked.len() {
        if let Some((r, _)) = lits.peek() {
            if r.start == i {
                let (r, v) = lits.next().unwrap();
                if !words.is_empty() {
                    out.push(Piece::Text(std::mem::take(&mut words)));
                }
                out.push(Piece::Literal(masked[r.clone()].to_string(), v));
                i = r.end;
                continue;
            }
        }
        let c = masked[i..].chars().next().unwrap();
        if c == SENTINEL {
            if !words.is_empty() {
                out.push(Piece::Text(std::mem::take(&mut words)));
            }
            out.push(Piece::Placeholder(columns.next().unwrap_or_default()));
        } else {
            words.push(c);
        }
        i += c.len_utf8();
    }
    if !words.is_empty() {
        out.push(Piece::Text(words));
    }
    out
}

/// The step's pattern: its fixed words, with `{}` for each slot.
fn pattern(pieces: &[Piece]) -> String {
    pieces
        .iter()
        .map(|p| match p {
            Piece::Text(t) => t.as_str(),
            _ => "{}",
        })
        .collect()
}

/// A step with `cell` filling each placeholder (a single Example has none).
fn render(keyword: Keyword, template: &[Piece], cell: impl Fn(&str) -> Option<String>) -> ResolvedStep {
    let mut text = String::new();
    let mut ranges = vec![];
    let mut bound = vec![];
    for p in template {
        match p {
            Piece::Text(t) => text.push_str(t),
            Piece::Literal(raw, v) => {
                ranges.push(text.len()..text.len() + raw.len());
                bound.push(v.clone());
                text.push_str(raw);
            }
            Piece::Placeholder(col) => {
                // Unfilled (an outline's own template steps): the placeholder stays as written.
                let fill = cell(col).unwrap_or_else(|| format!("<{col}>"));
                ranges.push(text.len()..text.len() + fill.len());
                bound.push(values::cell(&fill));
                text.push_str(&fill);
            }
        }
    }
    let found = values::extract_spans(&text);
    let mut slots: Vec<Slot> = bound.into_iter().map(|value| Slot { value, reads: vec![] }).collect();
    for (i, (r, _)) in found.iter().enumerate() {
        if let Some(k) = ranges.iter().position(|s| s.start < r.end && r.start < s.end) {
            slots[k].reads.push(i);
        }
    }
    ResolvedStep {
        keyword: keyword.as_str(),
        values: found.into_iter().map(|(_, v)| v).collect(),
        text,
        pattern: pattern(template),
        slots,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedRow {
    pub id: String,
    pub values: Vec<(String, Value)>,
    pub steps: Vec<ResolvedStep>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resolved {
    pub id: String,
    pub hash: String,
    /// The full SHA-256 behind `hash`, recorded by `exemplar seal` and checked by the gate.
    #[serde(skip)]
    pub full_hash: String,
    pub feature: String,
    pub spec_path: String,
    pub rule_id: String,
    pub rule_text: String,
    pub title: String,
    pub layers: Vec<String>,
    pub steps: Vec<ResolvedStep>,
    pub rows: Option<Vec<ResolvedRow>>,
}

impl Resolved {
    /// Every case the gate expects a test for: the example, or each row of it.
    pub fn cases(&self) -> Vec<String> {
        match &self.rows {
            None => vec![self.id.clone()],
            Some(rows) => rows.iter().map(|r| format!("{}{}", self.id, r.id)).collect(),
        }
    }
}

fn placeholder_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"<([a-z][a-z0-9_]*)>").unwrap())
}


/// Examples without an ID are skipped (lint reports them).
pub fn resolve(spec: &Spec) -> Vec<Resolved> {
    let f = &spec.feature;
    let mut out = vec![];
    for rule in &f.rules {
        for ex in &rule.examples {
            let Some(id) = &ex.id else { continue };
            let rows = ex.table.as_ref().map(|t| {
                t.rows
                    .iter()
                    .map(|r| {
                        // A placeholder with no column (lint reports it) is filled with nothing.
                        let get = |name: &str| Some(t.column(name).map(|c| r[c].clone()).unwrap_or_default());
                        let steps = ex.steps.iter().map(|s| render(s.keyword, &pieces(&s.text), get)).collect();
                        ResolvedRow {
                            id: r[0].clone(),
                            values: t.headers.iter().zip(r.iter()).skip(1).map(|(h, v)| (h.clone(), values::cell(v))).collect(),
                            steps,
                        }
                    })
                    .collect()
            });
            out.push(Resolved {
                id: id.clone(),
                hash: example_hash(rule, ex),
                full_hash: example_full_hash(rule, ex),
                feature: f.prefix.clone(),
                spec_path: spec.path.clone(),
                rule_id: rule.id.clone(),
                rule_text: rule.text.clone(),
                title: ex.title.clone(),
                layers: ex.layers.clone(),
                steps: ex.steps.iter().map(|s| render(s.keyword, &pieces(&s.text), |_| None)).collect(),
                rows,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(step: &ResolvedStep) -> Vec<(Value, Vec<usize>)> {
        step.slots.iter().map(|s| (s.value.clone(), s.reads.clone())).collect()
    }

    #[test]
    fn single_step_slots_are_its_typed_values() {
        let s = render(Keyword::Given, &pieces("the 10:00 slot tomorrow has 2 seats and \"Pat\" on a 60-minute shift"), |_| None);
        assert_eq!(s.pattern, "the {} slot tomorrow has {} seats and {} on a {}-minute shift");
        assert_eq!(
            slots(&s),
            vec![
                (Value::Time("10:00".into()), vec![0]),
                (Value::Number(2.0), vec![1]),
                (Value::String("Pat".into()), vec![2]),
                (Value::Number(60.0), vec![3]),
            ]
        );
    }

    #[test]
    fn outline_placeholders_are_slots_bound_to_their_cells() {
        let template = pieces("the <slot> slot is <bookable> at <times> for $5");
        let cells = |c: &str| Some(match c { "slot" => "17:00", "bookable" => "hidden", _ => "09:00, 10:00" }.to_string());
        let s = render(Keyword::Then, &template, cells);
        assert_eq!(s.text, "the 17:00 slot is hidden at 09:00, 10:00 for $5");
        assert_eq!(s.pattern, "the {} slot is {} at {} for {}");
        assert_eq!(
            slots(&s),
            vec![
                (Value::Time("17:00".into()), vec![0]),
                (Value::String("hidden".into()), vec![]),
                (Value::String("09:00, 10:00".into()), vec![1, 2]),
                (Value::Money(500), vec![3]),
            ]
        );
        // Every row shares the pattern; the outline's own template keeps its placeholders.
        let raw = render(Keyword::Then, &template, |_| None);
        assert_eq!(raw.pattern, s.pattern);
        assert_eq!(raw.text, "the <slot> slot is <bookable> at <times> for $5");
    }

    #[test]
    fn a_quoted_placeholder_is_one_slot_inside_fixed_quotes() {
        let s = render(Keyword::When, &pieces("a parent named \"<name>\" books"), |_| Some("Pat".into()));
        assert_eq!(s.pattern, "a parent named \"{}\" books");
        assert_eq!(s.text, "a parent named \"Pat\" books");
        assert_eq!(slots(&s), vec![(Value::String("Pat".into()), vec![0])]);
    }

    #[test]
    fn a_step_with_no_values_has_no_slots() {
        let s = render(Keyword::When, &pieces("the parent cancels the booking"), |_| None);
        assert_eq!(s.pattern, "the parent cancels the booking");
        assert!(s.slots.is_empty());
    }
}
