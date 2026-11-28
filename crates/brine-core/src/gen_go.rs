//! `brine gen go`: one Go file per spec, next to it (`booking.feature` -> `booking.gen.go`).
//!
//! The file belongs to the Go package of the spec's directory (`specs/booking.feature` ->
//! `package specs`), so every spec in a directory shares one package. It holds one
//! `*brinetest.ExampleSpec` var per example, named after its ID (`PICK_SEAT_001`), and
//! `<PREFIX>_EXAMPLES` listing them. A test imports the package (`<module>/specs`) and the
//! SDK (`github.com/devenjarvis/brine/packages/brinetest`).

use crate::gen_ts::const_name;
use crate::resolve::{Resolved, ResolvedStep};
use crate::values::Value;

/// The Go SDK's import path.
pub const SDK_MODULE: &str = "github.com/devenjarvis/brine/packages/brinetest";
/// The Go SDK's package name.
pub const SDK_PACKAGE: &str = "brinetest";

/// Where a spec's generated file goes.
pub fn module_path(spec_path: &str) -> String {
    match spec_path.strip_suffix(".feature") {
        Some(stem) => format!("{stem}.gen.go"),
        None => format!("{spec_path}.gen.go"),
    }
}

const KEYWORDS: &[&str] = &[
    "break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough", "for", "func", "go", "goto",
    "if", "import", "interface", "map", "package", "range", "return", "select", "struct", "switch", "type", "var",
];

/// A Go package name for a directory name: lowercase letters, digits and `_`; `specs` when
/// nothing usable is left (or the spec sits at the root); `_` added after a keyword.
pub fn package_ident(dir: &str) -> String {
    let p: String = dir.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    if p.is_empty() || p == "_" {
        "specs".into()
    } else if p.starts_with(|c: char| c.is_ascii_digit()) {
        format!("spec{p}")
    } else if KEYWORDS.contains(&p.as_str()) {
        format!("{p}_")
    } else {
        p
    }
}

/// The package of the generated file for the spec at `spec_path` (root-relative): its directory's name.
pub fn package_name(spec_path: &str) -> String {
    let dir = spec_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    package_ident(dir.rsplit('/').next().unwrap_or(""))
}

/// A Go interpreted string literal. Non-ASCII stays as is (Go source is UTF-8).
pub(crate) fn lit(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => o.push_str(&format!("\\x{:02x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn value(v: &Value) -> String {
    let p = SDK_PACKAGE;
    match v {
        Value::String(s) => format!("{p}.String({})", lit(s)),
        Value::Date(s) => format!("{p}.Date({})", lit(s)),
        Value::Time(s) => format!("{p}.Time({})", lit(s)),
        Value::Money(c) => format!("{p}.Money({c})"),
        Value::Number(n) => format!("{p}.Number({n:?})"),
    }
}

fn keyword(k: &str) -> String {
    format!("{SDK_PACKAGE}.{k}")
}

fn step(s: &ResolvedStep) -> String {
    let p = SDK_PACKAGE;
    let mut fields = vec![format!("Keyword: {}", keyword(s.keyword)), format!("Text: {}", lit(&s.text))];
    if !s.values.is_empty() {
        let values: Vec<String> = s.values.iter().map(value).collect();
        fields.push(format!("Values: []{p}.Value{{{}}}", values.join(", ")));
    }
    fields.push(format!("Pattern: {}", lit(&s.pattern)));
    if !s.slots.is_empty() {
        let slots: Vec<String> = s
            .slots
            .iter()
            .map(|x| {
                if x.reads.is_empty() {
                    format!("{{Value: {}}}", value(&x.value))
                } else {
                    let reads: Vec<String> = x.reads.iter().map(|i| i.to_string()).collect();
                    format!("{{Value: {}, Reads: []int{{{}}}}}", value(&x.value), reads.join(", "))
                }
            })
            .collect();
        fields.push(format!("Slots: []{p}.SlotSpec{{{}}}", slots.join(", ")));
    }
    format!("{{{}}}", fields.join(", "))
}

/// `key: value` lines, values aligned as gofmt aligns a run of single-line fields.
fn aligned(indent: &str, fields: &[(&str, String)]) -> String {
    let width = fields.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
    fields.iter().map(|(k, v)| format!("{indent}{k}:{} {v},\n", " ".repeat(width - k.len()))).collect()
}

fn example(r: &Resolved) -> String {
    let p = SDK_PACKAGE;
    let name = const_name(&r.id);
    let mut o = String::new();
    o.push_str(&format!("// {name} is {}: {}\n", r.id, r.title));
    o.push_str(&format!("var {name} = &{p}.ExampleSpec{{\n"));
    let layers: Vec<String> = r.layers.iter().map(|l| lit(l)).collect();
    o.push_str(&aligned(
        "\t",
        &[
            ("ID", lit(&r.id)),
            ("Hash", lit(&r.hash)),
            ("Feature", lit(&r.feature)),
            ("Spec", lit(&r.spec_path)),
            ("Rule", format!("{p}.RuleSpec{{ID: {}, Text: {}}}", lit(&r.rule_id), lit(&r.rule_text))),
            ("Title", lit(&r.title)),
            ("Layers", format!("[]string{{{}}}", layers.join(", "))),
        ],
    ));
    o.push_str(&format!("\tSteps: []{p}.StepSpec{{\n"));
    for s in &r.steps {
        o.push_str(&format!("\t\t{},\n", step(s)));
    }
    o.push_str("\t},\n");
    if let Some(rows) = &r.rows {
        o.push_str(&format!("\tRows: []{p}.RowSpec{{\n"));
        for row in rows {
            let cells: Vec<String> =
                row.values.iter().map(|(k, v)| format!("{{Column: {}, Value: {}}}", lit(k), value(v))).collect();
            o.push_str("\t\t{\n");
            o.push_str(&aligned("\t\t\t", &[("ID", lit(&row.id)), ("Values", format!("[]{p}.Cell{{{}}}", cells.join(", ")))]));
            o.push_str(&format!("\t\t\tSteps: []{p}.StepSpec{{\n"));
            for s in &row.steps {
                o.push_str(&format!("\t\t\t\t{},\n", step(s)));
            }
            o.push_str("\t\t\t},\n\t\t},\n");
        }
        o.push_str("\t},\n");
    }
    o.push_str("}\n");
    o
}

/// The examples' list var: `PICK_EXAMPLES`.
pub fn examples_name(prefix: &str) -> String {
    format!("{prefix}_EXAMPLES")
}

/// `package`: the Go package the file belongs to ([`package_name`] of the spec's path).
/// `prefix`: the feature's `Prefix:` (names the examples list).
pub fn generate(spec_path: &str, package: &str, prefix: &str, examples: &[Resolved]) -> String {
    let mut out = String::new();
    // The form Go tools recognise as generated code (https://go.dev/s/generatedcode).
    out.push_str(&format!("// Code generated by `brine gen go` from {spec_path}. DO NOT EDIT.\n"));
    out.push_str("// Change the spec and run it again. Money values are integer cents; dates and times\n");
    out.push_str("// are the strings written in the spec.\n\n");
    out.push_str(&format!("package {package}\n\n"));
    out.push_str(&format!("import \"{SDK_MODULE}\"\n\n"));
    for r in examples {
        out.push_str(&example(r));
        out.push('\n');
    }
    let list = examples_name(prefix);
    out.push_str(&format!("// {list} is every example in {spec_path}.\n"));
    out.push_str(&format!(
        "var {list} = []*{SDK_PACKAGE}.ExampleSpec{{{}}}\n",
        examples.iter().map(|r| const_name(&r.id)).collect::<Vec<_>>().join(", ")
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_names() {
        assert_eq!(package_name("specs/booking.feature"), "specs");
        assert_eq!(package_name("app/specs/pick-ups/booking.feature"), "pickups");
        assert_eq!(package_name("booking.feature"), "specs");
        assert_eq!(package_name("x/2024/booking.feature"), "spec2024");
        assert_eq!(package_name("x/Type/booking.feature"), "type_");
    }

    #[test]
    fn literals_escape() {
        assert_eq!(lit("a \"b\" \\ c\n"), r#""a \"b\" \\ c\n""#);
        assert_eq!(lit("caf\u{e9}\u{1}"), "\"caf\u{e9}\\x01\"");
        assert_eq!(value(&Value::Number(-1.0)), "brinetest.Number(-1.0)");
        assert_eq!(value(&Value::Number(2.5)), "brinetest.Number(2.5)");
        assert_eq!(value(&Value::Money(-150)), "brinetest.Money(-150)");
    }
}
