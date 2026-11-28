//! Parser for Exemplar specs: valid Gherkin, read strictly.
//!
//! ```gherkin
//! Feature: Pickup booking
//!   Prefix: PICK
//!   Free description lines.
//!   Terms:
//!     slot: one bookable start time
//!
//!   Rule: R1 A slot never has more active bookings than seats
//!     Always: ...
//!     Not: ...
//!
//!     @PICK-SEAT-001 @api
//!     Example: Booking the last seat
//!       Given ...
//!       When ...
//!       Then ...
//!
//!     @PICK-LEAD-001 @unit
//!     Scenario Outline: A table of cases
//!       Given ... <now>
//!       Then ... <bookable>
//!       Examples:
//!         | row | now   | bookable |
//!         | a   | 15:30 | hidden   |
//! ```
//!
//! Any Gherkin tool reads these files: `Prefix:`, `Terms:`, `Always:` and
//! `Not:` are description text to Gherkin, and IDs and layers are tags.
//! Exemplar reads the same lines strictly. Indentation is not significant;
//! `#` starts a comment line. `Background:` is refused: each example states
//! its own Givens.

use crate::model::*;
use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ParseError {
    pub path: String,
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.path, self.line, self.message)
    }
}

fn rule_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^Rule:\s*(R\d+)\s+(.+)$").unwrap())
}

fn prefix_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^Prefix:\s*([A-Z][A-Z0-9]*)$").unwrap())
}

/// An example ID tag (without `@`): `PICK-SEAT-001`.
pub fn id_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[A-Z][A-Z0-9]*(?:-[A-Z0-9]+)*-\d{3,}$").unwrap())
}

fn layer_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[a-z][a-z0-9_-]*$").unwrap())
}

/// `Example:`/`Scenario:` -> Single, `Scenario Outline:`/`Scenario Template:` -> Table.
fn example_header(line: &str) -> Option<(ExampleKind, &str)> {
    for (kw, kind) in [
        ("Scenario Outline:", ExampleKind::Table),
        ("Scenario Template:", ExampleKind::Table),
        ("Example:", ExampleKind::Single),
        ("Scenario:", ExampleKind::Single),
    ] {
        if let Some(rest) = line.strip_prefix(kw) {
            return Some((kind, rest.trim()));
        }
    }
    None
}

#[derive(PartialEq)]
enum Section {
    FeatureDescription,
    Terms,
    RuleDescription,
    Steps,
    ExamplesHeader,
}

struct PendingTags {
    line: usize,
    id: Option<String>,
    layers: Vec<String>,
}

pub fn parse(path: &str, source: &str) -> Result<Spec, ParseError> {
    let err = |line: usize, message: String| ParseError { path: path.to_string(), line, message };

    let mut feature: Option<Feature> = None;
    let mut prefix_seen = false;
    let mut section = Section::FeatureDescription;
    let mut tags: Option<PendingTags> = None;

    for (idx, raw) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() {
            if section == Section::Terms {
                section = Section::FeatureDescription;
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        if let Some(title) = line.strip_prefix("Feature:") {
            if feature.is_some() {
                return Err(err(line_no, "only one Feature per file".into()));
            }
            feature = Some(Feature {
                prefix: String::new(),
                title: title.trim().to_string(),
                description: vec![],
                terms: vec![],
                rules: vec![],
                line: line_no,
            });
            continue;
        }
        let f = match feature.as_mut() {
            Some(f) => f,
            None => return Err(err(line_no, "expected `Feature: Title` first".into())),
        };

        // Tags: `@PICK-SEAT-001 @api @ui` before an example.
        if line.starts_with('@') {
            if tags.is_some() {
                return Err(err(line_no, "put all of an example's tags on one line".into()));
            }
            let mut t = PendingTags { line: line_no, id: None, layers: vec![] };
            for tok in line.split_whitespace() {
                let name = tok
                    .strip_prefix('@')
                    .ok_or_else(|| err(line_no, format!("`{tok}`: every tag starts with @")))?;
                if id_re().is_match(name) {
                    if t.id.is_some() {
                        return Err(err(line_no, "an example has one ID tag".into()));
                    }
                    t.id = Some(name.to_string());
                } else if layer_re().is_match(name) {
                    t.layers.push(name.to_string());
                } else {
                    return Err(err(
                        line_no,
                        format!("tag `@{name}` is neither an ID (@{}-NAME-001) nor a layer (@api)", f.prefix_or("PREFIX")),
                    ));
                }
            }
            tags = Some(t);
            continue;
        }

        if line.starts_with("Background:") {
            return Err(err(line_no, "`Background:` isn't supported: give each example its own Givens".into()));
        }

        if let Some(c) = rule_re().captures(line) {
            if let Some(t) = &tags {
                return Err(err(t.line, "tags must be followed by an Example or Scenario Outline".into()));
            }
            section = Section::RuleDescription;
            f.rules.push(Rule {
                id: c[1].to_string(),
                text: c[2].trim().to_string(),
                always: vec![],
                nots: vec![],
                examples: vec![],
                line: line_no,
            });
            continue;
        }
        if line.starts_with("Rule:") {
            return Err(err(line_no, "expected `Rule: R1 statement`".into()));
        }

        if let Some((kind, title)) = example_header(line) {
            let rule = f.rules.last_mut().ok_or_else(|| err(line_no, "examples belong inside a `Rule:`".into()))?;
            if title.is_empty() {
                return Err(err(line_no, "an example needs a title".into()));
            }
            let t = tags.take();
            rule.examples.push(Example {
                id: t.as_ref().and_then(|t| t.id.clone()),
                kind,
                layers: t.as_ref().map(|t| t.layers.clone()).unwrap_or_default(),
                title: title.to_string(),
                steps: vec![],
                table: None,
                line: line_no,
                tag_line: t.map(|t| t.line),
            });
            section = Section::Steps;
            continue;
        }
        if let Some(t) = &tags {
            return Err(err(t.line, "tags must be followed by an Example or Scenario Outline".into()));
        }

        if line.starts_with("Examples:") || line.starts_with("Scenarios:") {
            let ex = current_example(f).ok_or_else(|| err(line_no, "`Examples:` outside a Scenario Outline".into()))?;
            if ex.kind != ExampleKind::Table {
                return Err(err(line_no, "`Examples:` belongs to a `Scenario Outline:`".into()));
            }
            if ex.table.is_some() || section == Section::ExamplesHeader {
                return Err(err(line_no, "one `Examples:` table per Scenario Outline".into()));
            }
            section = Section::ExamplesHeader;
            continue;
        }

        let first_word = line.split_whitespace().next().unwrap_or("");
        if let Some(keyword) = Keyword::parse(first_word) {
            if section != Section::Steps {
                return Err(err(line_no, format!("`{first_word}` outside an example's steps")));
            }
            let ex = current_example(f).ok_or_else(|| err(line_no, format!("`{first_word}` outside an example")))?;
            let text = line[first_word.len()..].trim().to_string();
            if text.is_empty() {
                return Err(err(line_no, format!("empty `{first_word}` step")));
            }
            ex.steps.push(Step { keyword, text, line: line_no });
            continue;
        }

        if line.starts_with('|') {
            if section != Section::ExamplesHeader {
                return Err(err(line_no, "a table goes under `Examples:` in a Scenario Outline".into()));
            }
            let ex = current_example(f).unwrap();
            let cells = split_row(line).ok_or_else(|| err(line_no, "a table row must start and end with `|`".into()))?;
            match ex.table.as_mut() {
                None => ex.table = Some(Table { headers: cells, rows: vec![], line: line_no }),
                Some(t) => {
                    if cells.len() != t.headers.len() {
                        return Err(err(line_no, format!("row has {} cells, the header has {}", cells.len(), t.headers.len())));
                    }
                    t.rows.push(cells);
                }
            }
            continue;
        }

        match section {
            Section::FeatureDescription | Section::Terms if f.rules.is_empty() => {
                if let Some(c) = prefix_re().captures(line) {
                    if prefix_seen {
                        return Err(err(line_no, "`Prefix:` given twice".into()));
                    }
                    prefix_seen = true;
                    f.prefix = c[1].to_string();
                } else if line.starts_with("Prefix:") {
                    return Err(err(line_no, "a prefix is capital letters and digits, e.g. `Prefix: PICK`".into()));
                } else if line == "Terms:" {
                    section = Section::Terms;
                } else if section == Section::Terms {
                    let (name, def) =
                        line.split_once(':').ok_or_else(|| err(line_no, "a term is `name: definition`".into()))?;
                    f.terms.push(Term { name: name.trim().to_string(), definition: def.trim().to_string(), line: line_no });
                } else {
                    f.description.push(line.to_string());
                }
            }
            Section::RuleDescription => {
                let rule = f.rules.last_mut().unwrap();
                if let Some(rest) = line.strip_prefix("Always:") {
                    rule.always.push(Statement { text: rest.trim().to_string(), line: line_no });
                } else if let Some(rest) = line.strip_prefix("Not:") {
                    rule.nots.push(Statement { text: rest.trim().to_string(), line: line_no });
                } else {
                    return Err(err(
                        line_no,
                        "under a Rule, only `Always:` and `Not:` lines (a spec has no free prose; put context in the Feature description)".into(),
                    ));
                }
            }
            _ => return Err(err(line_no, format!("unexpected line: {line}"))),
        }
    }

    if let Some(t) = &tags {
        return Err(err(t.line, "tags must be followed by an Example or Scenario Outline".into()));
    }
    let feature = feature.ok_or_else(|| err(1, "no Feature found".into()))?;
    if !prefix_seen {
        return Err(err(feature.line, "add `Prefix: PICK` (the ID prefix) right under the Feature line".into()));
    }
    Ok(Spec { path: path.to_string(), feature })
}

impl Feature {
    fn prefix_or<'a>(&'a self, fallback: &'a str) -> &'a str {
        if self.prefix.is_empty() {
            fallback
        } else {
            &self.prefix
        }
    }
}

fn current_example(f: &mut Feature) -> Option<&mut Example> {
    f.rules.last_mut()?.examples.last_mut()
}

/// Split `| a | "b | c" |` into cells, respecting quotes.
fn split_row(line: &str) -> Option<Vec<String>> {
    if !line.starts_with('|') || !line.ends_with('|') || line.len() < 2 {
        return None;
    }
    let inner = &line[1..line.len() - 1];
    let mut cells = vec![];
    let mut cur = String::new();
    let mut in_quote = false;
    for ch in inner.chars() {
        match ch {
            '"' => {
                in_quote = !in_quote;
                cur.push(ch);
            }
            '|' if !in_quote => {
                cells.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    cells.push(cur.trim().to_string());
    Some(cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "Feature: Pickup booking\n  Prefix: PICK\n  Parents book.\n  Terms:\n    slot: a start time\n\n  Rule: R1 One seat each\n    Always: never over\n    Not: cancelled ones count\n\n    @PICK-SEAT-001 @api @ui\n    Example: Last seat\n      Given 1 booking\n      When a parent books\n      Then the booking is pending\n\n    @unit\n    Scenario Outline: Table\n      Given now is <now>\n      Then it is <ok>\n      Examples:\n        | row | now   | ok  |\n        | a   | 15:30 | yes |\n";

    #[test]
    fn parses_the_full_shape() {
        let s = parse("x.feature", SRC).unwrap();
        let f = &s.feature;
        assert_eq!(f.prefix, "PICK");
        assert_eq!(f.description, vec!["Parents book."]);
        assert_eq!(f.terms[0].name, "slot");
        let r = &f.rules[0];
        assert_eq!((r.id.as_str(), r.text.as_str(), r.always.len(), r.nots.len()), ("R1", "One seat each", 1, 1));
        assert_eq!(r.examples[0].id.as_deref(), Some("PICK-SEAT-001"));
        assert_eq!(r.examples[0].layers, vec!["api", "ui"]);
        assert_eq!(r.examples[0].tag_line, Some(11));
        assert_eq!(r.examples[0].steps.len(), 3);
        assert_eq!(r.examples[1].id, None);
        assert_eq!(r.examples[1].kind, ExampleKind::Table);
        assert_eq!(r.examples[1].table.as_ref().unwrap().rows[0], vec!["a", "15:30", "yes"]);
    }

    #[test]
    fn rejects_ragged_rows_with_a_line_number() {
        let bad = SRC.replace("| a   | 15:30 | yes |", "| a | 15:30 |");
        let e = parse("x.feature", &bad).unwrap_err();
        assert_eq!(e.line, 23);
        assert!(e.message.contains("2 cells"));
    }

    #[test]
    fn strictness() {
        let cases = [
            (SRC.replace("  Prefix: PICK\n", ""), "add `Prefix: PICK`"),
            (SRC.replace("    Not: cancelled ones count\n", "    Some prose here\n"), "only `Always:` and `Not:`"),
            (SRC.replace("    @PICK-SEAT-001 @api @ui\n", "    @PICK-SEAT-001 @Api\n"), "neither an ID"),
            (SRC.replace("  Rule: R1 One seat each\n", "  Background:\n"), "`Background:` isn't supported"),
            (SRC.replace("      Examples:\n", ""), "goes under `Examples:`"),
        ];
        for (src, want) in cases {
            let e = parse("x.feature", &src).unwrap_err();
            assert!(e.message.contains(want), "{want}: got {}", e.message);
        }
    }

    #[test]
    fn keeps_pipes_inside_quotes() {
        assert_eq!(split_row(r#"| a | "x | y" |"#).unwrap(), vec!["a", "\"x | y\""]);
    }
}
