//! `exemplar scaffold`: a test skeleton for one example, using the SDK. The
//! tester fills in each step body; the steps, names and hash come from the spec.

use crate::gen_rust;
use crate::gen_ts::{const_name, module_path, SDK_PACKAGE};
use crate::resolve::Resolved;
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
        let vals = if step.values.is_empty() {
            String::new()
        } else {
            let v: Vec<String> = step.values.iter().map(|v| format!("{v:?}")).collect();
            let label = match &r.rows {
                Some(rows) => format!("values in row {}", rows[0].id),
                None => "values".to_string(),
            };
            format!(" [{label}: {}]", v.join(", "))
        };
        s.push_str(&format!("            .{}(|_w, _s| {{\n", method(step.keyword)));
        s.push_str(&format!("                // {} {}{vals}\n", step.keyword, r.steps[i].text));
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
    let template: Vec<&str> = r.steps.iter().map(|x| x.text.as_str()).collect();
    if r.rows.is_some() {
        s.push_str(&format!("scenario.rows({name}, '{}', (s, row) => {{\n", r.hash));
    } else {
        s.push_str(&format!("scenario({name}, '{}', (s) => {{\n", r.hash));
    }
    for (i, step) in steps.iter().enumerate() {
        let arg = if step.values.is_empty() {
            "()".to_string()
        } else {
            let names: Vec<String> = (0..step.values.len()).map(|n| format!("v{n}")).collect();
            format!("({{ values: [{}] }})", names.join(", "))
        };
        s.push_str(&format!("\ts.{}({arg} => {{\n", method(step.keyword)));
        s.push_str(&format!("\t\t// {} {}\n", step.keyword, template[i]));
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
