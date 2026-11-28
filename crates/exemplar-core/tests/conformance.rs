//! Golden tests: each `conformance/cases/<name>/input.feature` has expected
//! outputs beside it. `EXEMPLAR_BLESS=1 cargo test` rewrites them; review the
//! diff before committing. Every implementation of the format (this core, and
//! any port) must produce the same outputs.

use exemplar_core::{fmt, gen_rust, gen_ts, lint, parse, resolve};
use std::path::{Path, PathBuf};

const LAYERS: &[&str] = &["unit", "api", "ui", "e2e"];

fn cases() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/cases");
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    v.sort();
    v
}

fn check(path: &Path, actual: &str) {
    if std::env::var("EXEMPLAR_BLESS").is_ok() {
        std::fs::write(path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(path).unwrap_or_else(|_| panic!("missing {} (run with EXEMPLAR_BLESS=1)", path.display()));
    assert_eq!(actual, expected, "{} differs (EXEMPLAR_BLESS=1 to update)", path.display());
}

#[test]
fn conformance() {
    let layers: Vec<String> = LAYERS.iter().map(|s| s.to_string()).collect();
    for case in cases() {
        let src = std::fs::read_to_string(case.join("input.feature")).unwrap();
        let spec_path = "input.feature";

        let formatted = fmt::format(spec_path, &src).unwrap().output;
        check(&case.join("expected.fmt.feature"), &formatted);

        let spec = parse::parse(spec_path, &formatted).unwrap();
        let findings: String = lint::lint(std::slice::from_ref(&spec), &layers).iter().map(|f| format!("{f}\n")).collect();
        check(&case.join("expected.lint.txt"), &findings);

        let resolved = resolve::resolve(&spec);
        check(&case.join("expected.resolved.json"), &(serde_json::to_string_pretty(&resolved).unwrap() + "\n"));
        check(&case.join("expected.gen.ts"), &gen_ts::generate(spec_path, &resolved));
        check(&case.join("expected.gen.rs"), &gen_rust::generate(spec_path, &spec.feature.prefix, &resolved));
    }
}
