//! Runs the built `exemplar` binary on throwaway projects.

use std::fs;
use std::process::Command;

fn run(name: &str, spec: Option<&str>, args: &[&str]) -> (i32, String) {
    let root = std::env::temp_dir().join(format!("exemplar-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("specs")).unwrap();
    fs::write(root.join("exemplar.toml"), "[[layer]]\nname = \"api\"\ntests = [\"t/*.ts\"]\n").unwrap();
    if let Some(s) = spec {
        fs::write(root.join("specs/a.feature"), s).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_exemplar")).arg("--root").arg(&root).args(args).output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.code().unwrap(), text)
}

#[test]
fn gate_fails_with_no_specs() {
    let (code, out) = run("nospecs", None, &["gate"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("no examples") && out.contains("specs/**/*.feature"), "{out}");
}

#[test]
fn gate_fails_on_lint_error_and_shows_it() {
    // An example with no layer tag: lint error, and no gate row for it.
    let spec = "Feature: A\n  Prefix: AAA\n\n  Rule: R1 Things add up\n    @AAA-ONE-001\n    Example: One\n      Given 1\n      Then 1\n";
    let (code, out) = run("lint", Some(spec), &["gate"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("a.feature"), "{out}");
    let (code, json) = run("lintjson", Some(spec), &["gate", "--json"]);
    assert_eq!(code, 1);
    assert!(json.contains("\"lint\"") && json.contains("\"error\""), "{json}");
}

#[test]
fn bad_config_is_an_error() {
    let root = std::env::temp_dir().join(format!("exemplar-cli-cfg-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("exemplar.toml"), "require_seals = true\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_exemplar")).arg("--root").arg(&root).arg("gate").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("require_seals"));
}
