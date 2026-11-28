//! `exemplar scaffold`: a test skeleton for one example, using the SDK. The
//! tester fills in each step body; the steps, names and hash come from the spec.

use crate::gen_rust;
use crate::gen_ts::{const_name, module_path, SDK_PACKAGE};
use crate::resolve::{pieces, Piece, Resolved};
use crate::values::Value;
use std::path::{Component, Path, PathBuf};

/// Relative path from the file at `from` to the file at `to` (both root-relative).
pub fn relative_path(from: &str, to: &str) -> String {
    let from_dir: PathBuf = Path::new(from).parent().map(Path::to_path_buf).unwrap_or_default();
    let fc: Vec<Component> = from_dir.components().collect();
    let tc: Vec<Component> = Path::new(to).components().collect();
    let common = fc.iter().zip(tc.iter()).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".into(); fc.len() - common];
    parts.extend(tc[common..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    let mut s = parts.join("/");
    if !s.starts_with("..") {
        s = format!("./{s}");
    }
    s
}

/// Relative import specifier from the file at `from` to the module at `to` (both root-relative).
pub fn relative_import(from: &str, to: &str) -> String {
    relative_path(from, to).trim_end_matches(".ts").to_string()
}

fn method(keyword: &str) -> &'static str {
    match keyword {
        "Given" => "given",
        "When" => "when",
        "Then" => "then",
        "But" => "but",
        _ => "and",
    }
}

/// Words that make a poor name for the value next to them.
const STOPWORDS: &[&str] = &[
    "a", "an", "and", "as", "at", "by", "for", "from", "in", "is", "it", "of", "on", "or", "the", "to", "with",
];

/// Names TypeScript reserves (Rust's are in `gen_rust::KEYWORDS`).
const TS_RESERVED: &[&str] = &[
    "await", "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do", "else",
    "enum", "export", "extends", "false", "finally", "for", "function", "if", "implements", "import", "in",
    "instanceof", "interface", "let", "new", "null", "package", "private", "protected", "public", "return", "static",
    "super", "switch", "this", "throw", "true", "try", "typeof", "var", "void", "while", "with", "yield",
];

fn word(w: &str) -> Option<String> {
    let w: String = w.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    let usable = w.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && !STOPWORDS.contains(&w.as_str())
        && !TS_RESERVED.contains(&w.as_str())
        && !gen_rust::KEYWORDS.contains(&w.as_str());
    usable.then_some(w)
}

/// A name for each slot of a step, for the scaffold to write as `{name}`: a placeholder's
/// column; else the unit after a number (`2 seats` -> `seats`), the word before a string
/// (`volunteer "Pat"` -> `volunteer`), `time` or `date`. Repeats get `2`, `3`, ... The tester
/// can rename any of them.
pub fn slot_names(template: &str) -> Vec<String> {
    let ps = pieces(template);
    let text_at = |i: Option<usize>| match i.and_then(|i| ps.get(i)) {
        Some(Piece::Text(t)) => t.as_str(),
        _ => "",
    };
    let mut names: Vec<String> = vec![];
    for (i, p) in ps.iter().enumerate() {
        let base = match p {
            Piece::Text(_) => continue,
            Piece::Placeholder(col) => col.clone(),
            Piece::Literal(_, v) => {
                let after = text_at(Some(i + 1)).trim_start_matches('-').split_whitespace().next().and_then(word);
                let before = text_at(i.checked_sub(1)).split_whitespace().last().and_then(word);
                match v {
                    Value::Time(_) => "time".into(),
                    Value::Date(_) => "date".into(),
                    Value::Money(_) => after.unwrap_or_else(|| "amount".into()),
                    Value::Number(_) => after.unwrap_or_else(|| "n".into()),
                    Value::String(_) => before.unwrap_or_else(|| "text".into()),
                }
            }
        };
        let mut name = base.clone();
        let mut k = 2;
        while names.contains(&name) {
            name = format!("{base}{k}");
            k += 1;
        }
        names.push(name);
    }
    names
}

/// The step's words as a test writes them: its pattern with each `{}` named.
pub fn step_text(pattern: &str, names: &[String]) -> String {
    let mut out = String::new();
    let mut parts = pattern.split("{}");
    out.push_str(parts.next().unwrap_or_default());
    for (part, name) in parts.zip(names) {
        out.push_str(&format!("{{{name}}}"));
        out.push_str(part);
    }
    out
}

/// A single-quoted TypeScript string.
fn ts_str(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// The Rust accessor that reads a slot holding `v`.
fn rust_accessor(v: &Value) -> &'static str {
    match v {
        Value::String(_) => "str",
        Value::Time(_) => "time",
        Value::Date(_) => "date",
        Value::Money(_) => "money",
        Value::Number(n) if n.fract() == 0.0 => "int",
        Value::Number(_) => "num",
    }
}

/// A skeleton in the language `out_path` implies: Rust for `.rs`, else TypeScript.
pub fn scaffold(r: &Resolved, out_path: &str, with_imports: bool) -> Result<String, String> {
    if out_path.ends_with(".rs") {
        scaffold_rust(r, out_path, with_imports)
    } else {
        scaffold_ts(r, out_path, with_imports)
    }
}

fn first_steps(r: &Resolved) -> Result<&[crate::resolve::ResolvedStep], String> {
    match &r.rows {
        Some(rows) => match rows.first() {
            Some(row) => Ok(&row.steps),
            None => Err(format!("{} is a Scenario Outline whose table has no rows; add a row first", r.id)),
        },
        None => Ok(&r.steps),
    }
}

/// A `#[test]` using `exemplar-test`. The world is `()`: give it a type the steps share.
pub fn scaffold_rust(r: &Resolved, out_path: &str, with_imports: bool) -> Result<String, String> {
    let steps = first_steps(r)?;
    let m = gen_rust::module_name(&r.feature);
    let name = format!("{m}::{}", const_name(&r.id));
    let func = if r.rows.is_some() { "scenario_rows" } else { "scenario" };
    let mut s = String::new();
    if with_imports {
        s.push_str(&format!("use {}::{{{func}, Steps}};\n\n", gen_rust::SDK_CRATE));
        s.push_str(&format!("include!({:?});\n\n", relative_path(out_path, &gen_rust::module_path(&r.spec_path))));
    }
    s.push_str(&format!("/// {}: {}\n#[test]\nfn {}() {{\n", r.id, r.title, r.id.to_lowercase().replace('-', "_")));
    if r.rows.is_some() {
        s.push_str("    // row.id, row.get(\"column\"), row.str/int/num/money(\"column\"): the row's typed cells\n");
        s.push_str(&format!("    {func}(&{name}, {:?}, |_row| {{\n        Steps::new(())\n", r.hash));
    } else {
        s.push_str(&format!("    {func}(\n        &{name},\n        {:?},\n        Steps::new(())\n", r.hash));
    }
    for (i, step) in steps.iter().enumerate() {
        let names = slot_names(&r.steps[i].text);
        let text = step_text(&step.pattern, &names);
        s.push_str(&format!("            .{}({:?}, |_w, _s| {{\n", method(step.keyword), text));
        if !names.is_empty() {
            let reads: Vec<String> = names
                .iter()
                .zip(&step.slots)
                .map(|(n, slot)| format!("_s.{}({n:?})", rust_accessor(&slot.value)))
                .collect();
            s.push_str(&format!("                // {}\n", reads.join(", ")));
        }
        s.push_str("                todo!(\"not written yet\")\n");
        s.push_str("            })\n");
    }
    if r.rows.is_some() {
        s.push_str("    });\n}\n");
    } else {
        s.push_str("    );\n}\n");
    }
    Ok(s)
}

fn scaffold_ts(r: &Resolved, out_path: &str, with_imports: bool) -> Result<String, String> {
    let name = const_name(&r.id);
    let mut s = String::new();
    if with_imports {
        s.push_str(&format!("import {{ scenario }} from '{SDK_PACKAGE}';\n"));
        s.push_str(&format!("import {{ {name} }} from '{}';\n\n", relative_import(out_path, &module_path(&r.spec_path))));
    }
    let steps = first_steps(r)?;
    if r.rows.is_some() {
        s.push_str(&format!("scenario.rows({name}, '{}', (s, row) => {{\n", r.hash));
    } else {
        s.push_str(&format!("scenario({name}, '{}', (s) => {{\n", r.hash));
    }
    for (i, step) in steps.iter().enumerate() {
        let names = slot_names(&r.steps[i].text);
        let arg = if names.is_empty() { "()".to_string() } else { format!("({{ {} }})", names.join(", ")) };
        s.push_str(&format!("\ts.{}({}, {arg} => {{\n", method(step.keyword), ts_str(&step_text(&step.pattern, &names))));
        s.push_str("\t\tthrow new Error('not written yet');\n");
        s.push_str("\t});\n");
    }
    if r.rows.is_some() {
        s.push_str("\tvoid row; // row.id, row.values: the row's typed cells\n");
    }
    s.push_str("});\n");
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_imports() {
        assert_eq!(
            relative_import("workers/api/src/routes/x.spec.test.ts", "specs/pickups/booking.gen.ts"),
            "../../../../specs/pickups/booking.gen"
        );
        assert_eq!(relative_import("specs/x.test.ts", "specs/booking.gen.ts"), "./booking.gen");
    }

    #[test]
    fn slot_names_come_from_columns_units_and_neighbors() {
        assert_eq!(slot_names("the 10:00 slot tomorrow has 2 seats and 1 active booking"), vec!["time", "seats", "active"]);
        assert_eq!(slot_names("the 10:00 slot tomorrow has 0 seats left, 2 seats total"), vec!["time", "seats", "seats2"]);
        assert_eq!(slot_names("volunteer \"Pat\" has the email on file \"pat@example.com\""), vec!["volunteer", "file"]);
        assert_eq!(slot_names("the troop is in \"America/Chicago\" for $5 on 2026-03-02"), vec!["text", "amount", "date"]);
        assert_eq!(slot_names("exactly 1 of the 2 bookings is pending"), vec!["n", "bookings"]);
        assert_eq!(slot_names("the <slot> slot is <bookable> after 60-minute slots"), vec!["slot", "bookable", "minute"]);
    }

    #[test]
    fn step_text_names_each_slot() {
        let names = vec!["time".to_string(), "seats".to_string()];
        assert_eq!(step_text("the {} slot has {} seats", &names), "the {time} slot has {seats} seats");
        assert_eq!(step_text("the parent cancels", &[]), "the parent cancels");
        assert_eq!(ts_str("the parent's {n} boxes"), "'the parent\\'s {n} boxes'");
    }

    #[test]
    fn empty_outline_table_is_an_error_not_a_panic() {
        let r = Resolved {
            id: "PICK-A-001".into(),
            hash: "0000".into(),
            full_hash: String::new(),
            feature: "P".into(),
            spec_path: "specs/p.feature".into(),
            rule_id: "R1".into(),
            rule_text: "X".into(),
            title: "T".into(),
            layers: vec!["api".into()],
            steps: vec![],
            rows: Some(vec![]),
        };
        let err = scaffold(&r, "x.test.ts", true).unwrap_err();
        assert!(err.contains("PICK-A-001") && err.contains("no rows"), "{err}");
        let err = scaffold(&r, "tests/x.rs", true).unwrap_err();
        assert!(err.contains("PICK-A-001") && err.contains("no rows"), "{err}");
    }
}
