//! `exemplar fmt`: give new examples their IDs and align tables. Nothing else changes.
//!
//! An example written without an ID (`Example [api]: Title`) gets
//! `<PREFIX>-<NNN>`, one above the highest number used in the feature. Once
//! written, an ID never changes: tests, tickets and history point at it.

use crate::model::*;
use crate::parse::{parse, ParseError};
use regex::Regex;

pub struct FmtResult {
    pub output: String,
    pub assigned: Vec<(usize, String)>,
}

pub fn format(path: &str, source: &str) -> Result<FmtResult, ParseError> {
    let spec = parse(path, source)?;
    let f = &spec.feature;
    let trailing = Regex::new(r"-(\d{3})$").unwrap();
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

    for rule in &f.rules {
        for ex in &rule.examples {
            if ex.id.is_none() {
                let id = format!("{}-{:03}", f.prefix, next);
                next += 1;
                let idx = ex.line - 1;
                let raw = &lines[idx];
                let indent: String = raw.chars().take_while(|c| c.is_whitespace()).collect();
                let keyword = if ex.kind == ExampleKind::Table { "Examples" } else { "Example" };
                let rest = raw.trim()[keyword.len()..].trim_start().to_string();
                lines[idx] = format!("{indent}{keyword} {id} {rest}");
                assigned.push((ex.line, id));
            }
            if let Some(t) = &ex.table {
                align_table(&mut lines, t);
            }
        }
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
        let src = "Feature PICK: P\n\nRule R1: X\n  Example PICK-SEAT-004 [api]: A\n    Given a\n    Then b\n  Example [api]: B\n    Given a\n    Then b\n  Examples [unit]: C\n    Given <n>\n    Then <n>\n    | row | n |\n    | a | 100 |\n";
        let r = format("t", src).unwrap();
        assert_eq!(r.assigned.iter().map(|a| a.1.as_str()).collect::<Vec<_>>(), vec!["PICK-005", "PICK-006"]);
        assert!(r.output.contains("  Example PICK-005 [api]: B"));
        assert!(r.output.contains("  Examples PICK-006 [unit]: C"));
        assert!(r.output.contains("    | row | n   |\n    | a   | 100 |"));
        // Idempotent.
        assert_eq!(format("t", &r.output).unwrap().output, r.output);
    }
}
