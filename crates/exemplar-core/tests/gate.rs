//! The gate end to end, on a throwaway project: a spec, test files, JUnit results.

use exemplar_core::gate::{gate, Status};
use exemplar_core::{config::Config, load_specs, resolve, seal};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const SPEC: &str = "Feature: Shop\n  Prefix: SHOP\n\n  Rule: R1 A cart total is the sum of its prices\n    @SHOP-TOTAL-001 @unit\n    Example: One item\n      Given a cart with one $6 item\n      Then the total is $6.00\n\n    @SHOP-TOTAL-002 @unit @api\n    Example: Two items\n      Given a cart with two $6 items\n      Then the total is $12.00\n\n    @SHOP-TOTAL-003 @unit\n    Scenario Outline: Many\n      Given <n> items\n      Then the total is <total>\n      Examples:\n        | row | n | total |\n        | a   | 1 | $6    |\n        | b   | 2 | $12   |\n";

const CONFIG: &str = "specs = [\"specs/*.feature\"]\nrequire_seal = true\n\n[[layer]]\nname = \"api\"\ntests = [\"api/**/*.test.ts\"]\n\n[[layer]]\nname = \"unit\"\ntests = [\"src/**/*.test.ts\"]\n\n[results]\njunit = [\"reports/*.xml\"]\nbase = { \"reports/api.xml\" = \"api\" }\n";

fn project(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("exemplar-gate-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for d in ["specs", "src", "api", "reports"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    fs::write(root.join("exemplar.toml"), CONFIG).unwrap();
    fs::write(root.join("specs/shop.feature"), SPEC).unwrap();
    root
}

#[test]
fn reports_each_status() {
    let root = project("statuses");
    let cfg = Config::load(&root).unwrap();
    let examples: Vec<_> = load_specs(&cfg).unwrap().iter().flat_map(resolve::resolve).collect();
    let hash = |id: &str| examples.iter().find(|e| e.id == id).unwrap().hash.clone();
    let (h1, h2, h3) = (hash("SHOP-TOTAL-001"), hash("SHOP-TOTAL-002"), hash("SHOP-TOTAL-003"));

    // unit: 001 passes (sealed), 002 is stale, 003a passes, 003b fails.
    fs::write(root.join("src/cart.test.ts"), seal::seal("scenario(SHOP_TOTAL_001, () => {});\n")).unwrap();
    // api: 002 passes but the sealed file was edited afterward.
    let sealed = seal::seal("scenario(SHOP_TOTAL_002, () => {});\n");
    fs::write(root.join("api/cart.test.ts"), sealed.replace("() => {}", "() => { /* edited */ }")).unwrap();

    let junit = format!(
        r#"<testsuites>
  <testsuite name="src/cart.test.ts">
    <testcase classname="src/cart.test.ts" name="SHOP-TOTAL-001@{h1}: One item"/>
    <testcase classname="src/cart.test.ts" name="SHOP-TOTAL-002@0000: Two items"/>
    <testcase classname="src/cart.test.ts" name="SHOP-TOTAL-003a@{h3}: Many (row a)"/>
    <testcase classname="src/cart.test.ts" name="SHOP-TOTAL-003b@{h3}: Many (row b)"><failure message="THEN the total is $12 expected 1200 to be 1100"/></testcase>
  </testsuite>
</testsuites>"#
    );
    fs::write(root.join("reports/junit.xml"), junit).unwrap();
    // The api runner runs inside api/ and reports paths relative to it; [results] base maps it back.
    let api = format!(r#"<testsuite><testcase classname="cart.test.ts" name="SHOP-TOTAL-002@{h2}: Two items"/></testsuite>"#);
    fs::write(root.join("reports/api.xml"), api).unwrap();

    let report = gate(&cfg, &examples).unwrap();
    let got: BTreeMap<(String, String), Status> =
        report.results.iter().map(|r| ((r.case.clone(), r.layer.clone()), r.status)).collect();
    let at = |case: &str, layer: &str| got[&(case.to_string(), layer.to_string())];

    assert_eq!(at("SHOP-TOTAL-001", "unit"), Status::Pass);
    assert_eq!(at("SHOP-TOTAL-002", "unit"), Status::Stale);
    // `cart.test.ts` in api.xml resolves to api/cart.test.ts via base; its seal is broken.
    assert_eq!(at("SHOP-TOTAL-002", "api"), Status::Modified);
    assert_eq!(at("SHOP-TOTAL-003a", "unit"), Status::Pass);
    assert_eq!(at("SHOP-TOTAL-003b", "unit"), Status::Failing);
    assert!(!report.passed());
}

#[test]
fn missing_results_and_unsealed_files() {
    let root = project("missing");
    let cfg = Config::load(&root).unwrap();
    let examples: Vec<_> = load_specs(&cfg).unwrap().iter().flat_map(resolve::resolve).collect();
    let h1 = examples[0].hash.clone();
    fs::write(root.join("src/cart.test.ts"), "scenario(SHOP_TOTAL_001, () => {});\n").unwrap();
    fs::write(
        root.join("reports/junit.xml"),
        format!(r#"<testsuite><testcase classname="src/cart.test.ts" name="SHOP-TOTAL-001@{h1}: One item"/><testcase classname="src/cart.test.ts" name="SHOP-GONE-009@abcd: Old"/></testsuite>"#),
    )
    .unwrap();
    let report = gate(&cfg, &examples).unwrap();
    let first = report.results.iter().find(|r| r.case == "SHOP-TOTAL-001").unwrap();
    assert_eq!(first.status, Status::Unsealed);
    assert!(report.results.iter().filter(|r| r.case != "SHOP-TOTAL-001").all(|r| r.status == Status::Missing));
    assert!(report.warnings.iter().any(|w| w.message.contains("SHOP-GONE-009")));
}

#[test]
fn zero_examples_fails() {
    let root = project("zero");
    fs::remove_file(root.join("specs/shop.feature")).unwrap();
    let cfg = Config::load(&root).unwrap();
    let report = gate(&cfg, &[]).unwrap();
    assert!(!report.passed());
    let msg = report.problems.join("\n");
    assert!(msg.contains("no examples") && msg.contains("specs/*.feature"), "{msg}");
}

#[test]
fn lint_errors_fail_a_clean_report_but_warnings_do_not() {
    use exemplar_core::lint::{Finding, Severity};
    let root = project("lint");
    let cfg = Config::load(&root).unwrap();
    let examples: Vec<_> = load_specs(&cfg).unwrap().iter().flat_map(resolve::resolve).collect();
    let mut report = gate(&cfg, &examples).unwrap();
    report.results.clear(); // as if every case passed
    assert!(report.passed());
    let f = |severity| Finding { code: "x", severity, path: "a.feature".into(), line: 1, message: "m".into() };
    report.lint = vec![f(Severity::Warning)];
    assert!(report.passed());
    report.lint = vec![f(Severity::Error)];
    assert!(!report.passed());
    assert!(exemplar_core::gate::render(&report).contains("a.feature:1"));
}

#[test]
fn config_rejects_unknown_keys_and_bad_globs() {
    let load = |name: &str, toml: &str| {
        let root = std::env::temp_dir().join(format!("exemplar-cfg-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("exemplar.toml"), toml).unwrap();
        Config::load(&root)
    };
    let e = load("typo", "require_seals = true\n").unwrap_err();
    assert!(e.contains("require_seals"), "{e}");
    assert!(load("layerkey", "[[layer]]\nname = \"a\"\ntests = []\nextra = 1\n").is_err());
    assert!(load("reskey", "[results]\njunit = []\nbogus = 1\n").is_err());
    let e = load("g1", "specs = [\"specs/[.feature\"]\n").unwrap_err();
    assert!(e.contains("specs/[.feature"), "{e}");
    let e = load("g2", "[[layer]]\nname = \"a\"\ntests = [\"src/{a\"]\n").unwrap_err();
    assert!(e.contains("src/{a"), "{e}");
    let e = load("g3", "[results]\njunit = [\"r/[\"]\n").unwrap_err();
    assert!(e.contains("r/["), "{e}");
    assert!(load("ok", "require_seal = true\n").is_ok());
}
