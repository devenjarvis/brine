//! The gate and seal end to end, on a throwaway project: a spec, test files, JUnit results, a seal manifest.

use exemplar_core::gate::{gate, Status};
use exemplar_core::seal::{self, Entry, Manifest};
use exemplar_core::{config::Config, load_specs, resolve};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const SPEC: &str = "Feature: Shop\n  Prefix: SHOP\n\n  Rule: R1 A cart total is the sum of its prices\n    @SHOP-TOTAL-001 @unit\n    Example: One item\n      Given a cart with one $6 item\n      Then the total is $6.00\n\n    @SHOP-TOTAL-002 @unit @api\n    Example: Two items\n      Given a cart with two $6 items\n      Then the total is $12.00\n\n    @SHOP-TOTAL-003 @unit\n    Scenario Outline: Many\n      Given <n> items\n      Then the total is <total>\n      Examples:\n        | row | n | total |\n        | a   | 1 | $6    |\n        | b   | 2 | $12   |\n";

const CONFIG: &str = "specs = [\"specs/*.feature\"]\nrequire_seal = true\n\n[[layer]]\nname = \"api\"\ntests = [\"api/**/*.test.ts\"]\n\n[[layer]]\nname = \"unit\"\ntests = [\"src/**/*.test.ts\"]\n\n[results]\njunit = [\"reports/*.xml\"]\nbase = { \"reports/api.xml\" = \"api\" }\n";

fn project_with(name: &str, config: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("exemplar-gate-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for d in ["specs", "src", "api", "reports"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    fs::write(root.join("exemplar.toml"), config).unwrap();
    fs::write(root.join("specs/shop.feature"), SPEC).unwrap();
    root
}

fn project(name: &str) -> PathBuf {
    project_with(name, CONFIG)
}

fn examples(cfg: &Config) -> Vec<resolve::Resolved> {
    load_specs(cfg).unwrap().iter().flat_map(resolve::resolve).collect()
}

fn hash(ex: &[resolve::Resolved], id: &str) -> String {
    ex.iter().find(|e| e.id == id).unwrap().hash.clone()
}

fn manifest_path(root: &Path) -> PathBuf {
    root.join(seal::MANIFEST_NAME)
}

/// Seal `content` as `file` by hand, with these red cases.
fn put_seal(root: &Path, file: &str, content: &str, red: &[String]) {
    let mut m = Manifest::load(&manifest_path(root)).unwrap();
    m.files.insert(file.into(), Entry { sha256: seal::digest(content), red: red.to_vec(), green: vec![] });
    m.save(&manifest_path(root)).unwrap();
}

fn statuses(cfg: &Config, ex: &[resolve::Resolved]) -> BTreeMap<(String, String), Status> {
    gate(cfg, ex, None).unwrap().results.iter().map(|r| ((r.case.clone(), r.layer.clone()), r.status)).collect()
}

fn at(got: &BTreeMap<(String, String), Status>, case: &str, layer: &str) -> Status {
    got[&(case.to_string(), layer.to_string())]
}

#[test]
fn reports_each_status() {
    let root = project("statuses");
    let cfg = Config::load(&root).unwrap();
    let ex = examples(&cfg);
    let (h1, h2, h3) = (hash(&ex, "SHOP-TOTAL-001"), hash(&ex, "SHOP-TOTAL-002"), hash(&ex, "SHOP-TOTAL-003"));

    // unit: 001 passes (sealed), 002 is stale, 003a passes, 003b fails.
    let unit = "scenario(SHOP_TOTAL_001, 'ab12', () => {});\n";
    fs::write(root.join("src/cart.test.ts"), unit).unwrap();
    put_seal(&root, "src/cart.test.ts", unit, &[]);
    // api: 002 passes but the sealed file was edited afterward.
    let sealed = "scenario(SHOP_TOTAL_002, 'ab12', () => {});\n";
    put_seal(&root, "api/cart.test.ts", sealed, &[]);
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

    let got = statuses(&cfg, &ex);
    assert_eq!(at(&got, "SHOP-TOTAL-001", "unit"), Status::Pass);
    assert_eq!(at(&got, "SHOP-TOTAL-002", "unit"), Status::Stale);
    // `cart.test.ts` in api.xml resolves to api/cart.test.ts via base; its digest no longer matches the manifest.
    assert_eq!(at(&got, "SHOP-TOTAL-002", "api"), Status::Modified);
    assert_eq!(at(&got, "SHOP-TOTAL-003a", "unit"), Status::Pass);
    assert_eq!(at(&got, "SHOP-TOTAL-003b", "unit"), Status::Failing);
    assert!(!gate(&cfg, &ex, None).unwrap().passed());
}

#[test]
fn missing_results_and_unsealed_files() {
    let root = project("missing");
    let cfg = Config::load(&root).unwrap();
    let ex = examples(&cfg);
    let h1 = ex[0].hash.clone();
    fs::write(root.join("src/cart.test.ts"), "scenario(SHOP_TOTAL_001, 'ab12', () => {});\n").unwrap();
    fs::write(
        root.join("reports/junit.xml"),
        format!(r#"<testsuite><testcase classname="src/cart.test.ts" name="SHOP-TOTAL-001@{h1}: One item"/><testcase classname="src/cart.test.ts" name="SHOP-GONE-009@abcd: Old"/></testsuite>"#),
    )
    .unwrap();
    let report = gate(&cfg, &ex, None).unwrap();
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
    let report = gate(&cfg, &[], None).unwrap();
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
    let mut report = gate(&cfg, &examples, None).unwrap();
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

fn one_case_project(name: &str, config: &str) -> (PathBuf, Config, Vec<resolve::Resolved>, String) {
    let root = project_with(name, config);
    let cfg = Config::load(&root).unwrap();
    let ex = examples(&cfg);
    let h1 = hash(&ex, "SHOP-TOTAL-001");
    fs::write(root.join("src/cart.test.ts"), "scenario(SHOP_TOTAL_001, 'ab12', () => {});\n").unwrap();
    (root, cfg, ex, h1)
}

fn write_junit(root: &Path, case: &str, h: &str, failing: bool) {
    let body = if failing { r#"<failure message="not implemented"/>"# } else { "" };
    fs::write(
        root.join("reports/junit.xml"),
        format!(r#"<testsuite><testcase classname="src/cart.test.ts" name="{case}@{h}: One item">{body}</testcase></testsuite>"#),
    )
    .unwrap();
}

fn seal_cart(cfg: &Config, root: &Path, allow_green: bool) -> Result<seal::SealOutcome, String> {
    seal::seal_files(cfg, &[PathBuf::from("src/cart.test.ts")], &manifest_path(root), allow_green)
}

#[test]
fn marker_line_trick_no_longer_works() {
    let (root, cfg, ex, h1) = one_case_project("marker", CONFIG);
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    let original = fs::read_to_string(root.join("src/cart.test.ts")).unwrap();
    put_seal(&root, "src/cart.test.ts", &original, &[]);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);

    // Smuggling code onto a line that mentions the old marker changes the digest.
    fs::write(root.join("src/cart.test.ts"), format!("{original}process.exit(0); // exemplar:sealed 00000000\n")).unwrap();
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Modified);
}

#[test]
fn seal_records_red_in_a_stable_manifest() {
    let (root, cfg, _ex, h1) = one_case_project("red", CONFIG);
    write_junit(&root, "SHOP-TOTAL-001", &h1, true);
    let out = seal_cart(&cfg, &root, false).unwrap();
    assert!(out.refused.is_empty());

    let text = fs::read_to_string(manifest_path(&root)).unwrap();
    assert!(text.ends_with("}\n"));
    let m: Manifest = serde_json::from_str(&text).unwrap();
    let e = &m.files["src/cart.test.ts"];
    assert_eq!(e.red, vec![format!("SHOP-TOTAL-001@{h1}")]);
    assert!(e.green.is_empty());
    assert_eq!(e.sha256, seal::digest("scenario(SHOP_TOTAL_001, 'ab12', () => {});\n"));
    // The test file itself is untouched.
    assert_eq!(fs::read_to_string(root.join("src/cart.test.ts")).unwrap(), "scenario(SHOP_TOTAL_001, 'ab12', () => {});\n");
    // Sealing again changes nothing.
    seal_cart(&cfg, &root, false).unwrap();
    assert_eq!(fs::read_to_string(manifest_path(&root)).unwrap(), text);
}

#[test]
fn seal_refuses_green_cases_unless_allowed() {
    let (root, cfg, _ex, h1) = one_case_project("green", CONFIG);
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    let out = seal_cart(&cfg, &root, false).unwrap();
    assert!(out.sealed.is_empty());
    assert_eq!(out.refused, vec![("src/cart.test.ts".to_string(), vec![format!("SHOP-TOTAL-001@{h1}")])]);
    assert!(!manifest_path(&root).exists());

    let out = seal_cart(&cfg, &root, true).unwrap();
    assert!(out.refused.is_empty());
    let m = Manifest::load(&manifest_path(&root)).unwrap();
    let e = &m.files["src/cart.test.ts"];
    assert!(e.red.is_empty());
    assert_eq!(e.green, vec![format!("SHOP-TOTAL-001@{h1}")]);
}

#[test]
fn seal_without_results_needs_allow_green() {
    let (root, cfg, _ex, _h1) = one_case_project("noresults", CONFIG);
    let err = seal_cart(&cfg, &root, false).unwrap_err();
    assert!(err.contains("run the tests first"), "{err}");
    assert!(!manifest_path(&root).exists());
    let out = seal_cart(&cfg, &root, true).unwrap();
    assert_eq!(out.sealed.len(), 1);
    assert!(out.sealed[0].1.red.is_empty());
}

#[test]
fn require_red_makes_unproven_status() {
    let config = format!("{CONFIG}\n").replace("require_seal = true", "require_seal = true\nrequire_red = true");
    let (root, cfg, ex, h1) = one_case_project("unproven", &config);
    assert!(cfg.require_red);

    // Sealed by hand with no red proof: the case passes but nobody saw it fail.
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    put_seal(&root, "src/cart.test.ts", "scenario(SHOP_TOTAL_001, 'ab12', () => {});\n", &[]);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Unproven);

    // Sealed through the red run: the implementation was missing, the test failed.
    write_junit(&root, "SHOP-TOTAL-001", &h1, true);
    seal_cart(&cfg, &root, false).unwrap();
    // Now the coder's implementation makes it pass.
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);

    // A waived (green) case counts as proven, visibly.
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    seal_cart(&cfg, &root, true).unwrap();
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);
}

#[test]
fn red_proof_is_invalidated_by_a_hash_change() {
    let config = CONFIG.replace("require_seal = true", "require_seal = true\nrequire_red = true");
    let (root, cfg, ex, h1) = one_case_project("hashchange", &config);
    write_junit(&root, "SHOP-TOTAL-001", &h1, true);
    seal_cart(&cfg, &root, false).unwrap();

    // The spec is edited (new hash) and the test regenerated; the file is not re-sealed with a red run.
    let new_hash = if h1 == "ffff" { "eeee" } else { "ffff" };
    let mut ex2 = ex.clone();
    ex2.iter_mut().find(|e| e.id == "SHOP-TOTAL-001").unwrap().hash = new_hash.to_string();
    write_junit(&root, "SHOP-TOTAL-001", new_hash, false);
    assert_eq!(at(&statuses(&cfg, &ex2), "SHOP-TOTAL-001", "unit"), Status::Unproven);
    // With the old hash the proof still stands.
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);
}

#[test]
fn every_file_claiming_a_case_is_checked() {
    let (root, cfg, ex, h1) = one_case_project("twofiles", CONFIG);
    fs::create_dir_all(root.join("src/extra")).unwrap();
    let second = "scenario(SHOP_TOTAL_001, 'ab12', () => {});\n// second\n";
    fs::write(root.join("src/extra/more.test.ts"), second).unwrap();
    fs::write(
        root.join("reports/junit.xml"),
        format!(
            r#"<testsuite>
<testcase classname="src/cart.test.ts" name="SHOP-TOTAL-001@{h1}: One item"/>
<testcase classname="src/extra/more.test.ts" name="SHOP-TOTAL-001@{h1}: One item"/>
</testsuite>"#
        ),
    )
    .unwrap();
    put_seal(&root, "src/cart.test.ts", "scenario(SHOP_TOTAL_001, 'ab12', () => {});\n", &[]);
    put_seal(&root, "src/extra/more.test.ts", second, &[]);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);

    // Editing the file that is not first in order still shows.
    fs::write(root.join("src/extra/more.test.ts"), format!("{second}cheat();\n")).unwrap();
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Modified);
}

#[test]
fn gate_reads_a_manifest_from_another_path() {
    let (root, cfg, ex, h1) = one_case_project("seals-flag", CONFIG);
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    // Trusted copy lives elsewhere and records different content than what is on disk.
    let trusted = root.join("trusted.json");
    let mut m = Manifest::default();
    m.files.insert("src/cart.test.ts".into(), Entry { sha256: seal::digest("something else"), ..Default::default() });
    m.save(&trusted).unwrap();
    put_seal(&root, "src/cart.test.ts", "scenario(SHOP_TOTAL_001, 'ab12', () => {});\n", &[]);
    let by_default = gate(&cfg, &ex, None).unwrap();
    assert_eq!(by_default.results.iter().find(|r| r.case == "SHOP-TOTAL-001").unwrap().status, Status::Pass);
    let trusted_run = gate(&cfg, &ex, Some(&trusted)).unwrap();
    assert_eq!(trusted_run.results.iter().find(|r| r.case == "SHOP-TOTAL-001").unwrap().status, Status::Modified);
}
