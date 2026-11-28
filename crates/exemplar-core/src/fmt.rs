//! `exemplar fmt`: give new examples their ID tags and align tables. Nothing else changes.
//!
//! An example written without an ID tag gets `@<PREFIX>-<NNN>`, one above
//! the highest number used in the feature: added at the front of its tag line
//! (`@api` -> `@PICK-016 @api`), or on a new tag line above it. Once written,
//! an ID never changes: tests, tickets and history point at it.

use crate::model::*;
use crate::parse::{parse, ParseError};
use regex::Regex;

pub struct FmtResult {
    pub output: String,
    /// (line of the example header in the input, assigned ID)
    pub assigned: Vec<(usize, String)>,
}

pub fn format(path: &str, source: &str) -> Result<FmtResult, ParseError> {
    let spec = parse(path, source)?;
    let f = &spec.feature;
    let trailing = Regex::new(r"-(\d{3,})$").unwrap();
    let mut next = f
        .rules
        .iter()
        .flat_map(|r| r.examples.iter())
        .filter_map(|e| e.id.as_ref())
        .filter_map(|id| trailing.captures(id).and_then(|c| c[1].parse::<u32>().ok()))
        .max()
        .unwrap_or(0)
        + 1;

    let mut lines: Vec<String> = source.lines().map(String::from).collect();
    let mut assigned = vec![];
    // (index to insert before, line) for examples with no tag line at all; applied bottom-up.
    let mut inserts: Vec<(usize, String)> = vec![];

    for rule in &f.rules {
        for ex in &rule.examples {
            if let Some(t) = &ex.table {
                align_table(&mut lines, t);
            }
            if ex.id.is_some() {
                continue;
            }
            let id = format!("{}-{:03}", f.prefix, next);
            next += 1;
            assigned.push((ex.line, id.clone()));
            match ex.tag_line {
                Some(tl) => {
                    let raw = &lines[tl - 1];
                    let indent: String = raw.chars().take_while(|c| c.is_whitespace()).collect();
                    lines[tl - 1] = format!("{indent}@{id} {}", raw.trim());
                }
                None => {
                    let raw = &lines[ex.line - 1];
                    let indent: String = raw.chars().take_while(|c| c.is_whitespace()).collect();
                    inserts.push((ex.line - 1, format!("{indent}@{id}")));
                }
            }
        }
    }
    for (idx, line) in inserts.into_iter().rev() {
        lines.insert(idx, line);
    }

    let mut output = lines.join("\n");
    if source.ends_with('\n') {
        output.push('\n');
    }
    Ok(FmtResult { output, assigned })
}

fn align_table(lines: &mut [String], t: &Table) {
    let all: Vec<&Vec<String>> = std::iter::once(&t.headers).chain(t.rows.iter()).collect();
    let cols = t.headers.len();
    let widths: Vec<usize> =
        (0..cols).map(|c| all.iter().map(|r| r[c].chars().count()).max().unwrap_or(0)).collect();
    for (i, row) in all.iter().enumerate() {
        let idx = t.line - 1 + i;
        let indent: String = lines[idx].chars().take_while(|c| c.is_whitespace()).collect();
        let cells: Vec<String> = row
            .iter()
            .enumerate()
            .map(|(c, v)| format!("{v}{}", " ".repeat(widths[c] - v.chars().count())))
            .collect();
        lines[idx] = format!("{indent}| {} |", cells.join(" | "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigns_next_ids_and_aligns() {
        let src = "Feature: P\n  Prefix: PICK\n\n  Rule: R1 X\n    @PICK-SEAT-004 @api\n    Example: A\n      Given a\n      Then b\n\n    @api\n    Example: B\n      Given a\n      Then b\n\n    Scenario Outline: C\n      Given <n>\n      Then <n>\n      Examples:\n        | row | n |\n        | a | 100 |\n";
        let r = format("t", src).unwrap();
        assert_eq!(r.assigned.iter().map(|a| a.1.as_str()).collect::<Vec<_>>(), vec!["PICK-005", "PICK-006"]);
        assert!(r.output.contains("    @PICK-005 @api\n    Example: B"));
        assert!(r.output.contains("    @PICK-006\n    Scenario Outline: C"));
        assert!(r.output.contains("        | row | n   |\n        | a   | 100 |"));
        // Idempotent.
        assert_eq!(format("t", &r.output).unwrap().output, r.output);
    }

    #[test]
    fn ids_past_999_still_parse() {
        let src = "Feature: P\n  Prefix: PICK\n\n  Rule: R1 X\n    @PICK-999 @api\n    Example: A\n      Given a\n      Then b\n\n    @api\n    Example: B\n      Given a\n      Then b\n";
        let r = format("t", src).unwrap();
        assert_eq!(r.assigned[0].1, "PICK-1000");
        let again = parse("t", &r.output).unwrap();
        assert_eq!(again.feature.rules[0].examples[1].id.as_deref(), Some("PICK-1000"));
        // The next one continues from 1000, not from its last three digits.
        let more = format!("{}\n    @api\n    Example: C\n      Given a\n      Then b\n", r.output.trim_end());
        assert_eq!(format("t", &more).unwrap().assigned[0].1, "PICK-1001");
    }
}
