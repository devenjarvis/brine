//! Line-oriented parser for the Exemplar dialect.
//!
//! ```text
//! Feature PICK: Pickup booking
//!   Free description lines.
//!
//! Terms:
//!   slot: one bookable start time
//!
//! Rule R1: A slot never has more active bookings than seats
//!   Always: ...
//!   Not: ...
//!
//!   Example PICK-SEAT-001 [api]: Booking the last seat
//!     Given ...
//!     When ...
//!     Then ...
//!
//!   Examples PICK-LEAD-001 [unit]: A table of cases
//!     Given ... <now>
//!     Then ... <bookable>
//!     | row | now   | bookable |
//!     | a   | 15:30 | hidden   |
//! ```
//!
//! Indentation is not significant; keywords are. `#` starts a comment line.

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

fn feature_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^Feature\s+([A-Z][A-Z0-9]*):\s*(.+)$").unwrap())
}

fn rule_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^Rule\s+(R\d+):\s*(.+)$").unwrap())
}

/// `Example ID [layers]: Title`, ID and layers optional.
fn example_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"^(Examples?)(?:\s+([A-Z][A-Z0-9]*(?:-[A-Z0-9]+)*))?(?:\s+\[([^\]]*)\])?\s*:\s*(.+)$").unwrap()
    })
}

pub fn parse(path: &str, source: &str) -> Result<Spec, ParseError> {
    let err = |line: usize, message: String| ParseError { path: path.to_string(), line, message };

    let mut feature: Option<Feature> = None;
    let mut in_terms = false;
    let mut in_description = false;

    for (idx, raw) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() {
            in_description = false;
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        if let Some(c) = feature_re().captures(line) {
            if feature.is_some() {
                return Err(err(line_no, "only one Feature per file".into()));
            }
            feature = Some(Feature {
                prefix: c[1].to_string(),
                title: c[2].trim().to_string(),
                description: vec![],
                terms: vec![],
                rules: vec![],
                line: line_no,
            });
            in_description = true;
            continue;
        }

        let f = match feature.as_mut() {
            Some(f) => f,
            None => return Err(err(line_no, "expected `Feature PREFIX: Title` first".into())),
        };

        if line == "Terms:" {
            in_terms = true;
            in_description = false;
            continue;
        }

        if let Some(c) = rule_re().captures(line) {
            in_terms = false;
            in_description = false;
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

        if let Some(rest) = line.strip_prefix("Always:") {
            let rule = f.rules.last_mut().ok_or_else(|| err(line_no, "`Always:` outside a Rule".into()))?;
            if !rule.examples.is_empty() {
                return Err(err(line_no, "`Always:` must come before the rule's examples".into()));
            }
            rule.always.push(Statement { text: rest.trim().to_string(), line: line_no });
            continue;
        }

        if let Some(rest) = line.strip_prefix("Not:") {
            let rule = f.rules.last_mut().ok_or_else(|| err(line_no, "`Not:` outside a Rule".into()))?;
            if !rule.examples.is_empty() {
                return Err(err(line_no, "`Not:` must come before the rule's examples".into()));
            }
            rule.nots.push(Statement { text: rest.trim().to_string(), line: line_no });
            continue;
        }

        if line.starts_with("Example") {
            let c = example_re().captures(line).ok_or_else(|| {
                err(line_no, "expected `Example ID [layers]: Title` (ID and layers may be left out)".into())
            })?;
            let rule = f.rules.last_mut().ok_or_else(|| err(line_no, "Example outside a Rule".into()))?;
            let kind = if &c[1] == "Examples" { ExampleKind::Table } else { ExampleKind::Single };
            let layers = c
                .get(3)
                .map(|m| {
                    m.as_str().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
                })
                .unwrap_or_default();
            rule.examples.push(Example {
                id: c.get(2).map(|m| m.as_str().to_string()),
                kind,
                layers,
                title: c[4].trim().to_string(),
                steps: vec![],
                table: None,
                line: line_no,
            });
            continue;
        }

        let first_word = line.split_whitespace().next().unwrap_or("");
        if let Some(keyword) = Keyword::parse(first_word) {
            let example = current_example(f).ok_or_else(|| err(line_no, format!("`{first_word}` outside an Example")))?;
            if example.table.is_some() {
                return Err(err(line_no, "steps must come before the table".into()));
            }
            let text = line[first_word.len()..].trim().to_string();
            if text.is_empty() {
                return Err(err(line_no, format!("empty `{first_word}` step")));
            }
            example.steps.push(Step { keyword, text, line: line_no });
            continue;
        }

        if line.starts_with('|') {
            let example = current_example(f).ok_or_else(|| err(line_no, "table outside an Example".into()))?;
            let cells = split_row(line).ok_or_else(|| err(line_no, "a table row must start and end with `|`".into()))?;
            match example.table.as_mut() {
                None => example.table = Some(Table { headers: cells, rows: vec![], line: line_no }),
                Some(t) => {
                    if cells.len() != t.headers.len() {
                        return Err(err(
                            line_no,
                            format!("row has {} cells, the header has {}", cells.len(), t.headers.len()),
                        ));
                    }
                    t.rows.push(cells);
                }
            }
            continue;
        }

        if in_terms {
            let (name, def) = line
                .split_once(':')
                .ok_or_else(|| err(line_no, "a term is `name: definition`".into()))?;
            f.terms.push(Term { name: name.trim().to_string(), definition: def.trim().to_string(), line: line_no });
            continue;
        }

        if in_description && f.rules.is_empty() {
            f.description.push(line.to_string());
            continue;
        }

        return Err(err(line_no, format!("unexpected line: {line}")));
    }

    let feature = feature.ok_or_else(|| err(1, "no Feature found".into()))?;
    Ok(Spec { path: path.to_string(), feature })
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

    const SRC: &str = "Feature PICK: Pickup booking\n  Parents book.\n\nTerms:\n  slot: a start time\n\nRule R1: One seat each\n  Always: never over\n  Not: cancelled ones count\n\n  Example PICK-SEAT-001 [api, ui]: Last seat\n    Given 1 booking\n    When a parent books\n    Then the booking is pending\n\n  Examples [unit]: Table\n    Given now is <now>\n    Then it is <ok>\n    | row | now   | ok  |\n    | a   | 15:30 | yes |\n";

    #[test]
    fn parses_the_full_shape() {
        let s = parse("x.exemplar", SRC).unwrap();
        let f = &s.feature;
        assert_eq!(f.prefix, "PICK");
        assert_eq!(f.description, vec!["Parents book."]);
        assert_eq!(f.terms[0].name, "slot");
        let r = &f.rules[0];
        assert_eq!((r.id.as_str(), r.always.len(), r.nots.len()), ("R1", 1, 1));
        assert_eq!(r.examples[0].id.as_deref(), Some("PICK-SEAT-001"));
        assert_eq!(r.examples[0].layers, vec!["api", "ui"]);
        assert_eq!(r.examples[0].steps.len(), 3);
        assert_eq!(r.examples[1].id, None);
        assert_eq!(r.examples[1].kind, ExampleKind::Table);
        assert_eq!(r.examples[1].table.as_ref().unwrap().rows[0], vec!["a", "15:30", "yes"]);
    }

    #[test]
    fn rejects_ragged_rows_with_a_line_number() {
        let bad = SRC.replace("| a   | 15:30 | yes |", "| a | 15:30 |");
        let e = parse("x.exemplar", &bad).unwrap_err();
        assert_eq!(e.line, 20);
        assert!(e.message.contains("2 cells"));
    }

    #[test]
    fn keeps_pipes_inside_quotes() {
        assert_eq!(split_row(r#"| a | "x | y" |"#).unwrap(), vec!["a", "\"x | y\""]);
    }
}
