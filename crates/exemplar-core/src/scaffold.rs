//! `exemplar scaffold`: a test skeleton for one example, using the SDK. The
//! tester fills in each step body; the steps, names and hash come from the spec.

use crate::gen_ts::{const_name, module_path, SDK_PACKAGE};
use crate::resolve::Resolved;
use std::path::{Component, Path, PathBuf};

/// Relative import specifier from the file at `from` to the module at `to` (both root-relative).
pub fn relative_import(from: &str, to: &str) -> String {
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
    s.trim_end_matches(".ts").to_string()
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

pub fn scaffold(r: &Resolved, out_path: &str, with_imports: bool) -> Result<String, String> {
    let name = const_name(&r.id);
    let mut s = String::new();
    if with_imports {
        s.push_str(&format!("import {{ scenario }} from '{SDK_PACKAGE}';\n"));
        s.push_str(&format!("import {{ {name} }} from '{}';\n\n", relative_import(out_path, &module_path(&r.spec_path))));
    }
    let steps = match &r.rows {
        Some(rows) => match rows.first() {
            Some(row) => &row.steps,
            None => return Err(format!("{} is a Scenario Outline whose table has no rows; add a row first", r.id)),
        },
        None => &r.steps,
    };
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
    }
}
