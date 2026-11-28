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

/// Seal `content` as `file` by hand, with these red cases, against the specs' current text.
fn put_seal(root: &Path, file: &str, content: &str, red: &[String]) {
    let mut m = Manifest::load(&manifest_path(root)).unwrap();
    let texts = examples(&Config::load(root).unwrap()).iter().map(|e| (e.id.clone(), e.full_hash.clone())).collect();
    m.files.insert(file.into(), Entry { sha256: seal::digest(content), examples: texts, red: red.to_vec(), green: vec![] });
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
    let ok = load("policy", "require_assertions = true\nrequire_values_read = true\n[results]\ndir = \"out\"\nrequire_run = true\n").unwrap();
    assert!(ok.require_assertions && ok.require_values_read && ok.results.require_run && ok.results.dir == "out");
    assert_eq!(load("dirdefault", "").unwrap().results.dir, ".exemplar/results");
    assert!(load("typed", "require_typed_outcomes = true\n").unwrap().lint_options().require_typed_outcomes);
    assert!(!load("typeddefault", "").unwrap().require_typed_outcomes);
    assert!(load("typedtypo", "require_typed_outcome = true\n").unwrap_err().contains("require_typed_outcome"));
    assert!(load("strictvals", "require_value_read = true\n").unwrap_err().contains("require_value_read"));
    assert!(load("runtypo", "[results]\nrequire_runs = true\n").unwrap_err().contains("require_runs"));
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
    seal::seal_files(cfg, &examples(cfg), &[PathBuf::from("src/cart.test.ts")], &manifest_path(root), allow_green)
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

    // The spec is edited (new hash) and the test re-pinned; the file is not re-sealed with a red run.
    let new_hash = if h1 == "ffff" { "eeee" } else { "ffff" };
    let mut ex2 = ex.clone();
    ex2.iter_mut().find(|e| e.id == "SHOP-TOTAL-001").unwrap().hash = new_hash.to_string();
    write_junit(&root, "SHOP-TOTAL-001", new_hash, false);
    assert_eq!(at(&statuses(&cfg, &ex2), "SHOP-TOTAL-001", "unit"), Status::Unproven);
    // A real spec edit changes the full hash too, which the seal recorded: stale, before any proof is checked.
    ex2.iter_mut().find(|e| e.id == "SHOP-TOTAL-001").unwrap().full_hash = "0".repeat(64);
    assert_eq!(at(&statuses(&cfg, &ex2), "SHOP-TOTAL-001", "unit"), Status::Stale);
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

// ---- SDK records (JSONL) and `exemplar run` ----

const SDK_CONFIG: &str = "specs = [\"specs/*.feature\"]\nrequire_seal = true\n\n[[layer]]\nname = \"api\"\ntests = [\"api/**/*.test.ts\"]\n\n[[layer]]\nname = \"unit\"\ntests = [\"src/**/*.test.ts\"]\n\n[results]\njunit = [\"reports/*.xml\"]\n";

/// One SDK record for SHOP-TOTAL-001 (`Given a cart with one $6 item` / `Then the total is $6.00`).
fn record(run: Option<&str>, case: &str, pin: &str, outcome: &str, at: u64, then_assertions: Option<u64>, then_read: &[usize]) -> String {
    let (example, row) = match case.strip_prefix("SHOP-TOTAL-003") {
        Some(r) if !r.is_empty() => ("SHOP-TOTAL-003".to_string(), Some(r.to_string())),
        _ => (case.to_string(), None),
    };
    serde_json::json!({
        "version": 1, "run": run, "sdk": "test", "case": case, "example": example, "row": row,
        "pin": pin, "title": "One item", "file": "src/cart.test.ts", "outcome": outcome, "message": if outcome == "failed" { "THEN boom" } else { "" },
        "at": at,
        "steps": [
            {"index": 0, "keyword": "Given", "outcome": "passed", "outcome_step": false, "assertions": 0, "values": 1, "values_read": []},
            {"index": 1, "keyword": "Then", "outcome": "passed", "outcome_step": true, "assertions": then_assertions, "values": 1, "values_read": then_read}
        ]
    })
    .to_string()
}

/// Record a run as `exemplar run` would: `runs/<id>/*.jsonl`, the tree as it is now, and `latest.json`.
fn put_run(root: &Path, id: &str, started: u64, files: &[(&str, String)]) {
    put_run_exiting(root, id, started, files, Some(0));
}

fn put_run_exiting(root: &Path, id: &str, started: u64, files: &[(&str, String)], exit_code: Option<i32>) {
    let dir = root.join(".exemplar/results");
    let run_dir = dir.join("runs").join(id);
    fs::create_dir_all(&run_dir).unwrap();
    for (name, body) in files {
        fs::write(run_dir.join(name), body).unwrap();
    }
    let tree = exemplar_core::tree::scan(&Config::load(root).unwrap()).unwrap();
    exemplar_core::tree::save(&run_dir, &tree).unwrap();
    let m = exemplar_core::results::RunManifest {
        version: exemplar_core::results::RUN_VERSION,
        run: id.into(),
        dir: format!("runs/{id}"),
        command: vec!["test".into()],
        started,
        finished: started + 1,
        exit_code,
        tree: Some(tree.fingerprint()),
    };
    fs::write(dir.join("latest.json"), serde_json::to_string(&m).unwrap()).unwrap();
}

fn put_loose(root: &Path, name: &str, body: String) {
    let dir = root.join(".exemplar/results");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(name), body).unwrap();
}

fn sealed_cart(name: &str, config: &str) -> (PathBuf, Config, Vec<resolve::Resolved>, String) {
    let (root, cfg, ex, h1) = one_case_project(name, config);
    put_seal(&root, "src/cart.test.ts", "scenario(SHOP_TOTAL_001, 'ab12', () => {});\n", &[]);
    (root, cfg, ex, h1)
}

fn detail(cfg: &Config, ex: &[resolve::Resolved], case: &str) -> (Status, String) {
    let r = gate(cfg, ex, None).unwrap();
    let c = r.results.iter().find(|r| r.case == case).unwrap();
    (c.status, c.detail.clone())
}

#[test]
fn sdk_records_count_by_their_fields() {
    let (root, cfg, ex, h1) = sealed_cart("sdk-fields", SDK_CONFIG);
    // No test name to pattern-match: case, pin and file are fields.
    put_run(&root, "r1", 0, &[("a.jsonl", record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 5, Some(1), &[0]))]);
    let report = gate(&cfg, &ex, None).unwrap();
    assert_eq!(report.run.as_deref(), Some("r1"));
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);

    put_run(&root, "r2", 0, &[("a.jsonl", record(Some("r2"), "SHOP-TOTAL-001", &h1, "failed", 5, Some(1), &[0]))]);
    assert_eq!(detail(&cfg, &ex, "SHOP-TOTAL-001"), (Status::Failing, "THEN boom".into()));
    put_run(&root, "r3", 0, &[("a.jsonl", record(Some("r3"), "SHOP-TOTAL-001", "0000", "passed", 5, Some(1), &[0]))]);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Stale);
    // A record for a row, several lines in one file.
    let h3 = hash(&ex, "SHOP-TOTAL-003");
    let two = format!("{}\n{}\n", record(Some("r4"), "SHOP-TOTAL-003a", &h3, "passed", 5, Some(1), &[0]), record(Some("r4"), "SHOP-TOTAL-003b", &h3, "failed", 5, Some(1), &[0]));
    put_run(&root, "r4", 0, &[("rows.jsonl", two)]);
    let got = statuses(&cfg, &ex);
    assert_eq!(at(&got, "SHOP-TOTAL-003a", "unit"), Status::Pass);
    assert_eq!(at(&got, "SHOP-TOTAL-003b", "unit"), Status::Failing);
    // The previous run's directory is not read: only the latest counts.
    assert_eq!(at(&got, "SHOP-TOTAL-001", "unit"), Status::Missing);
}

#[test]
fn a_malformed_record_is_an_error_naming_its_line() {
    let (root, cfg, ex, h1) = sealed_cart("sdk-bad", SDK_CONFIG);
    put_loose(&root, "a.jsonl", format!("{}\n{{\"version\":1}}\n", record(None, "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0])));
    let e = gate(&cfg, &ex, None).unwrap_err();
    assert!(e.starts_with(".exemplar/results/a.jsonl:2: "), "{e}");
}

#[test]
fn require_run_counts_only_the_latest_run() {
    let config = SDK_CONFIG.replace("[results]\n", "[results]\nrequire_run = true\n");
    let (root, cfg, ex, h1) = sealed_cart("sdk-require-run", &config);
    // Loose records (no run) and JUnit, but no run recorded: nothing counts, and the gate says why.
    put_loose(&root, "loose.jsonl", record(None, "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]));
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    let report = gate(&cfg, &ex, None).unwrap();
    assert!(report.problems.iter().any(|p| p.contains("no `exemplar run` recorded")), "{:?}", report.problems);
    assert!(!report.passed());
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Missing);
    assert!(seal_cart(&cfg, &root, true).unwrap_err().contains("no `exemplar run` recorded"));

    // A run that started after the JUnit file was written: the stale JUnit is ignored too.
    let later = exemplar_core::results::now_ms() + 60_000;
    put_run(&root, "r1", later, &[]);
    let report = gate(&cfg, &ex, None).unwrap();
    assert!(report.problems.is_empty());
    assert!(report.warnings.iter().any(|w| w.message.contains("reports/junit.xml: older than the latest run")), "{:?}", report.warnings);
    assert!(report.warnings.iter().any(|w| w.message.contains("not from an `exemplar run`")), "{:?}", report.warnings);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Missing);

    // A record in the run's directory carrying another run's ID (left over, or written by hand) is ignored.
    fs::remove_file(root.join("reports/junit.xml")).unwrap();
    put_run(&root, "r2", 0, &[("a.jsonl", record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]))]);
    let report = gate(&cfg, &ex, None).unwrap();
    assert!(report.warnings.iter().any(|w| w.message.contains("from run \"r1\", not the latest run r2")), "{:?}", report.warnings);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Missing);

    // The run's own record counts.
    put_run(&root, "r3", 0, &[("a.jsonl", record(Some("r3"), "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]))]);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);
}

#[test]
fn loose_records_and_the_run_merge_newest_first() {
    let (root, cfg, ex, h1) = sealed_cart("sdk-merge", SDK_CONFIG);
    // Without require_run, records written outside a run (EXEMPLAR_RESULTS_DIR set by hand) count.
    put_loose(&root, "a.jsonl", record(None, "SHOP-TOTAL-001", &h1, "failed", 10, Some(1), &[0]));
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Failing);
    // A later run supersedes the older loose record for the same case and file...
    put_run(&root, "r1", 0, &[("a.jsonl", record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 20, Some(1), &[0]))]);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);
    // ...and a later loose record supersedes the run.
    put_loose(&root, "a.jsonl", record(None, "SHOP-TOTAL-001", &h1, "failed", 30, Some(1), &[0]));
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Failing);
}

#[test]
fn junit_is_a_fallback_for_tests_the_sdk_does_not_report() {
    let (root, cfg, ex, h1) = sealed_cart("sdk-junit", SDK_CONFIG);
    // The same test, reported by the SDK (passed) and by the runner's JUnit reporter (failed, say a retry):
    // the SDK record wins for that case and file.
    write_junit(&root, "SHOP-TOTAL-001", &h1, true);
    put_run(&root, "r1", 0, &[("a.jsonl", record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]))]);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);
    // A JUnit test for a case the SDK did not report still counts.
    let h2 = hash(&ex, "SHOP-TOTAL-002");
    fs::write(
        root.join("reports/junit.xml"),
        format!(r#"<testsuite><testcase classname="src/cart.test.ts" name="SHOP-TOTAL-002@{h2}: Two"><failure message="no"/></testcase></testsuite>"#),
    )
    .unwrap();
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-002", "unit"), Status::Failing);
}

#[test]
fn require_assertions_and_values_read_are_gate_policy() {
    let config = SDK_CONFIG.replace("require_seal = true", "require_seal = true\nrequire_assertions = true\nrequire_values_read = true");
    let (root, cfg, ex, h1) = sealed_cart("sdk-policy", &config);
    let run = |assertions: Option<u64>, read: &[usize]| {
        put_run(&root, "r1", 0, &[("a.jsonl", record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 1, assertions, read))]);
    };
    run(Some(1), &[0]);
    assert_eq!(detail(&cfg, &ex, "SHOP-TOTAL-001").0, Status::Pass);
    // The Given reads nothing: only outcome steps are checked.
    run(Some(1), &[]);
    assert_eq!(detail(&cfg, &ex, "SHOP-TOTAL-001"), (Status::Unread, "THEN the total is $6.00: never read value 0 (money 600)".into()));
    run(Some(0), &[0]);
    assert_eq!(detail(&cfg, &ex, "SHOP-TOTAL-001"), (Status::Unasserted, "THEN the total is $6.00: made no assertion".into()));
    run(None, &[0]);
    assert_eq!(detail(&cfg, &ex, "SHOP-TOTAL-001").1, "THEN the total is $6.00: the SDK could not count its assertions");

    // A record that leaves out the Then step.
    let mut r: serde_json::Value = serde_json::from_str(&record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0])).unwrap();
    r["steps"].as_array_mut().unwrap().pop();
    put_run(&root, "r1", 0, &[("a.jsonl", r.to_string())]);
    assert_eq!(detail(&cfg, &ex, "SHOP-TOTAL-001"), (Status::Unasserted, "THEN the total is $6.00: not reported by the SDK".into()));

    // JUnit has no step facts, so it cannot meet the policy.
    fs::remove_dir_all(root.join(".exemplar")).unwrap();
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    let (st, d) = detail(&cfg, &ex, "SHOP-TOTAL-001");
    assert_eq!(st, Status::Unasserted);
    assert!(d.contains("no step facts") && d.contains("reports/junit.xml"), "{d}");

    // A failing case is failing, whatever its facts; a modified file is modified first.
    run(Some(0), &[]);
    fs::write(root.join("src/cart.test.ts"), "changed").unwrap();
    assert_eq!(detail(&cfg, &ex, "SHOP-TOTAL-001").0, Status::Modified);
}

#[test]
fn seal_reads_the_red_run_from_sdk_records() {
    let config = SDK_CONFIG.replace("[results]\n", "[results]\nrequire_run = true\n");
    let (root, cfg, _ex, h1) = one_case_project("sdk-seal", &config);
    put_run(&root, "r1", 0, &[("a.jsonl", record(Some("r1"), "SHOP-TOTAL-001", &h1, "failed", 1, Some(1), &[0]))]);
    let out = seal_cart(&cfg, &root, false).unwrap();
    assert!(out.refused.is_empty());
    assert_eq!(Manifest::load(&manifest_path(&root)).unwrap().files["src/cart.test.ts"].red, vec![format!("SHOP-TOTAL-001@{h1}")]);
    put_run(&root, "r2", 0, &[("a.jsonl", record(Some("r2"), "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]))]);
    assert_eq!(seal_cart(&cfg, &root, false).unwrap().refused.len(), 1);
}

mod booking {
    include!("../../../conformance/cases/booking/expected.gen.rs");
}

#[test]
fn the_rust_sdk_writes_records_core_reads() {
    use exemplar_test::{Runner, Steps};
    let dir = std::env::temp_dir().join(format!("exemplar-core-sdk-records-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let runner = Runner { results_dir: Some(dir.clone()), run_id: Some("r9".into()) };
    let steps = |row: &'static exemplar_test::RowSpec| {
        Steps::new(())
            .given("pickup hours on Mondays from {open} to {close} with {minutes}-minute slots", |_, _| {})
            .and("a lead time of {hours} hours", |_, _| {})
            .and("troop time now is {now} on {date}", |_, _| {})
            .when("the slots for {date} are listed", |_, _| {})
            .then("the {slot} slot is {bookable}", move |_, s| {
                s.assert(!s.time("slot").is_empty() && !row.str("bookable").is_empty(), "a slot")
            })
    };
    runner.run_rows(&booking::pick::PICK_LEAD_001, "07b5", steps);
    let mut records = vec![];
    for e in fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        records.extend(exemplar_core::results::parse_records(&fs::read_to_string(&p).unwrap(), &p.display().to_string()).unwrap());
    }
    records.sort_by(|a, b| a.case.cmp(&b.case));
    assert_eq!(records.iter().map(|r| r.case.as_str()).collect::<Vec<_>>(), ["PICK-LEAD-001a", "PICK-LEAD-001b", "PICK-LEAD-001c", "PICK-LEAD-001d"]);
    let a = &records[0];
    assert_eq!((a.run.as_deref(), a.row.as_deref(), a.pin.as_str(), a.file.as_str()), (Some("r9"), Some("a"), "07b5", "crates/exemplar-core/tests/gate.rs"));
    assert_eq!(a.outcome, exemplar_core::results::Outcome::Passed);
    let then = &a.steps[4];
    assert_eq!((then.keyword.as_str(), then.outcome_step, then.assertions, then.values, then.values_read.clone()), ("Then", true, Some(1), 1, vec![0]));
    // Strings with quotes survive the SDK's JSON.
    let quoted = exemplar_test::record(None, &exemplar_test::CaseResult { name: "n".into(), error: Some("a \"b\"\n\tc".into()), steps: vec![], seconds: 0.0 }, &booking::pick::PICK_SEAT_001, "6a8a", None, "src/lead \"quoted\".rs");
    let r = &exemplar_core::results::parse_records(&quoted, "q").unwrap()[0];
    assert_eq!((r.file.as_str(), r.message.as_str()), ("src/lead \"quoted\".rs", "a \"b\"\n\tc"));
    let _ = fs::remove_dir_all(&dir);
}

// ---- Results that do not reflect the tree ----

/// Only SHOP-TOTAL-001 (unit), so a clean report can pass.
fn only_001(ex: &[resolve::Resolved]) -> Vec<resolve::Resolved> {
    ex.iter().filter(|e| e.id == "SHOP-TOTAL-001").cloned().collect()
}

fn require_run_config() -> String {
    SDK_CONFIG.replace("[results]\n", "[results]\nrequire_run = true\n")
}

#[test]
fn the_normal_flow_passes() {
    let (root, cfg, ex, h1) = sealed_cart("flow", &require_run_config());
    fs::write(root.join("src/cart.ts"), "export const total = 600;\n").unwrap();
    put_run(&root, "r1", 0, &[("a.jsonl", record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]))]);
    let report = gate(&cfg, &only_001(&ex), None).unwrap();
    assert!(report.passed(), "{:?} {:?}", report.problems, report.results);
}

#[test]
fn a_run_whose_command_failed_fails_the_gate_but_seals() {
    let (root, cfg, ex, h1) = sealed_cart("exit", &require_run_config());
    let pass = || vec![("a.jsonl", record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]))];
    // Every record passed, but the command exited 101 (say, another test binary failed or crashed).
    put_run_exiting(&root, "r1", 0, &pass(), Some(101));
    let report = gate(&cfg, &only_001(&ex), None).unwrap();
    assert!(!report.passed());
    assert!(report.problems.iter().any(|p| p.contains("exited with code 101") && p.contains("require_clean_exit")), "{:?}", report.problems);
    put_run_exiting(&root, "r1", 0, &pass(), None);
    assert!(gate(&cfg, &only_001(&ex), None).unwrap().problems.iter().any(|p| p.contains("ended by a signal")));
    // It can be turned off.
    let off = Config::load(&root).map(|mut c| {
        c.results.require_clean_exit = false;
        c
    });
    assert!(gate(&off.unwrap(), &only_001(&ex), None).unwrap().passed());

    // Seal reads red runs, which exit non-zero.
    put_run_exiting(&root, "r2", 0, &[("a.jsonl", record(Some("r2"), "SHOP-TOTAL-001", &h1, "failed", 1, Some(1), &[0]))], Some(101));
    let out = seal_cart(&cfg, &root, false).unwrap();
    assert!(out.refused.is_empty() && out.sealed.len() == 1, "{out:?}");
}

#[test]
fn a_run_of_another_tree_fails_the_gate() {
    let (root, cfg, ex, h1) = sealed_cart("stale-tree", &require_run_config());
    fs::write(root.join("src/cart.ts"), "export const total = 600;\n").unwrap();
    put_run(&root, "r1", 0, &[("a.jsonl", record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]))]);
    assert!(gate(&cfg, &only_001(&ex), None).unwrap().passed());

    // The implementation changes after the run, and the gate is run without running the tests again.
    fs::write(root.join("src/cart.ts"), "export const total = 0; // bug\n").unwrap();
    let report = gate(&cfg, &only_001(&ex), None).unwrap();
    assert!(!report.passed());
    let p = report.problems.join("\n");
    assert!(p.contains("the tree changed since the latest run (r1) started: src/cart.ts;") && p.contains("exemplar run -- test"), "{p}");
    // A new file counts, and so does a removed one.
    fs::write(root.join("src/cart.ts"), "export const total = 600;\n").unwrap();
    assert!(gate(&cfg, &only_001(&ex), None).unwrap().passed());
    fs::write(root.join("src/extra.ts"), "x").unwrap();
    assert!(gate(&cfg, &only_001(&ex), None).unwrap().problems.join("\n").contains(": src/extra.ts;"));
    fs::remove_file(root.join("src/extra.ts")).unwrap();
    fs::remove_file(root.join("src/cart.ts")).unwrap();
    assert!(gate(&cfg, &only_001(&ex), None).unwrap().problems.join("\n").contains(": src/cart.ts;"));
    fs::write(root.join("src/cart.ts"), "export const total = 600;\n").unwrap();

    // Sealing, writing results and JUnit files do not change the tree.
    seal_cart(&cfg, &root, true).unwrap();
    write_junit(&root, "SHOP-TOTAL-002", &h1, false);
    put_loose(&root, "loose.jsonl", record(None, "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]));
    assert!(gate(&cfg, &only_001(&ex), None).unwrap().problems.is_empty());

    // It can be turned off; a run with no fingerprint fails while it is on.
    let mut off = Config::load(&root).unwrap();
    off.results.require_current_tree = false;
    fs::write(root.join("src/cart.ts"), "export const total = 0;\n").unwrap();
    assert!(gate(&off, &only_001(&ex), None).unwrap().passed());
    let latest = root.join(".exemplar/results/latest.json");
    let mut m: serde_json::Value = serde_json::from_str(&fs::read_to_string(&latest).unwrap()).unwrap();
    m["tree"] = serde_json::Value::Null;
    fs::write(&latest, m.to_string()).unwrap();
    assert!(gate(&cfg, &only_001(&ex), None).unwrap().problems.join("\n").contains("recorded no tree fingerprint"));

    // An old manifest (version 1, no tree) says to run again.
    m["version"] = 1.into();
    fs::write(&latest, m.to_string()).unwrap();
    let e = gate(&cfg, &only_001(&ex), None).unwrap_err();
    assert!(e.contains("version 1 is not supported (expected 2); run the tests again"), "{e}");
}

#[test]
fn tree_globs_choose_the_files() {
    let config = require_run_config().replace("[results]\n", "[results]\ntree = [\"src/**\"]\n");
    let (root, cfg, ex, h1) = sealed_cart("tree-globs", &config);
    put_run(&root, "r1", 0, &[("a.jsonl", record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]))]);
    fs::write(root.join("notes.txt"), "outside the globs").unwrap();
    assert!(gate(&cfg, &only_001(&ex), None).unwrap().passed());
    fs::write(root.join("src/cart.ts"), "inside").unwrap();
    assert!(gate(&cfg, &only_001(&ex), None).unwrap().problems.join("\n").contains(": src/cart.ts;"));
}

#[test]
fn the_git_tree_counts_tracked_modified_and_untracked_files() {
    let root = std::env::temp_dir().join(format!("exemplar-tree-git-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .is_ok_and(|o| o.status.success())
    };
    if !git(&["init", "-q"]) {
        eprintln!("git not available; skipped");
        return;
    }
    fs::write(root.join("exemplar.toml"), "").unwrap();
    fs::write(root.join(".gitignore"), "build/\n.exemplar/\n").unwrap();
    fs::write(root.join("src/a.rs"), "a").unwrap();
    assert!(git(&["add", "."]) && git(&["commit", "-q", "-m", "init"]));
    let cfg = Config::load(&root).unwrap();
    let scan = || exemplar_core::tree::scan(&cfg).unwrap();
    let t0 = scan();
    assert_eq!(t0.source, "git");
    assert_eq!(t0.files.keys().collect::<Vec<_>>(), [".gitignore", "exemplar.toml", "src/a.rs"]);

    // Ignored files and the results directory do not count.
    fs::create_dir_all(root.join("build")).unwrap();
    fs::write(root.join("build/out"), "x").unwrap();
    fs::create_dir_all(root.join(".exemplar/results")).unwrap();
    fs::write(root.join(".exemplar/results/r.jsonl"), "x").unwrap();
    fs::write(root.join("exemplar.seals.json"), "{}").unwrap();
    assert_eq!(scan().fingerprint(), t0.fingerprint());

    // A modified tracked file, an untracked one, a deleted one.
    fs::write(root.join("src/a.rs"), "b").unwrap();
    assert_eq!(t0.changed(&scan()), ["src/a.rs"]);
    fs::write(root.join("src/a.rs"), "a").unwrap();
    assert_eq!(scan().fingerprint(), t0.fingerprint());
    fs::write(root.join("src/new.rs"), "n").unwrap();
    assert_eq!(t0.changed(&scan()), ["src/new.rs"]);
    fs::remove_file(root.join("src/new.rs")).unwrap();
    fs::remove_file(root.join("src/a.rs")).unwrap();
    assert_eq!(t0.changed(&scan()), ["src/a.rs"]);

    // The same content has the same id, committed or not: run, commit, gate passes.
    fs::write(root.join("src/a.rs"), "c").unwrap();
    let dirty = scan();
    assert!(git(&["commit", "-q", "-am", "c"]));
    assert_eq!(scan().fingerprint(), dirty.fingerprint());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn disagreeing_records_for_one_case_fail_it() {
    // A second test binary reports the same case and file as passed (say, a forged one): every record counts.
    let (root, cfg, ex, h1) = sealed_cart("disagree", &require_run_config());
    let failed = record(Some("r1"), "SHOP-TOTAL-001", &h1, "failed", 1, Some(1), &[0]);
    let passed = record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 2, Some(1), &[0]);
    put_run(&root, "r1", 0, &[("a--1.jsonl", failed), ("a--2.jsonl", passed)]);
    let (st, d) = detail(&cfg, &ex, "SHOP-TOTAL-001");
    assert_eq!(st, Status::Failing);
    assert!(d.starts_with("THEN boom (1 other record(s) for this case in src/cart.test.ts did not fail"), "{d}");
}

#[test]
fn an_empty_results_file_is_reported() {
    let (root, cfg, ex, h1) = sealed_cart("empty-jsonl", &require_run_config());
    put_run(&root, "r1", 0, &[("a.jsonl", String::new()), ("b.jsonl", record(Some("r1"), "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]))]);
    let report = gate(&cfg, &only_001(&ex), None).unwrap();
    assert!(!report.passed());
    assert!(report.problems.iter().any(|p| p.contains("runs/r1/a.jsonl: no records (empty, or cut off")), "{:?}", report.problems);
    // Without require_run it is a warning.
    let (root, cfg, ex, h1) = sealed_cart("empty-jsonl-loose", SDK_CONFIG);
    put_loose(&root, "a.jsonl", "\n".into());
    put_loose(&root, "b.jsonl", record(None, "SHOP-TOTAL-001", &h1, "passed", 1, Some(1), &[0]));
    let report = gate(&cfg, &only_001(&ex), None).unwrap();
    assert!(report.passed(), "{:?}", report.problems);
    assert!(report.warnings.iter().any(|w| w.message.contains(".exemplar/results/a.jsonl: no records")), "{:?}", report.warnings);
}

// ---- Integrity of the seal: pin collisions, exact digests, removed tests ----

/// Write `spec`, then reword SHOP-TOTAL-001's title until its 4-character hash is
/// `want` again, as a coder could: about 65k tries on average. Returns the new spec.
fn collide(root: &Path, spec: &str, want: &str) -> String {
    fs::write(root.join("specs/shop.feature"), spec).unwrap();
    let specs = load_specs(&Config::load(root).unwrap()).unwrap();
    let rule = &specs[0].feature.rules[0];
    let mut ex = rule.examples[0].clone();
    let title = ex.title.clone();
    let n = (0..5_000_000)
        .find(|n| {
            ex.title = format!("{title} (take {n})");
            exemplar_core::hash::example_hash(rule, &ex) == want
        })
        .expect("no collision found");
    spec.replacen(&format!("Example: {title}\n"), &format!("Example: {title} (take {n})\n"), 1)
}

#[test]
fn a_reworded_spec_that_keeps_the_pin_is_stale() {
    let config = CONFIG.replace("require_seal = true", "require_seal = true\nrequire_red = true");
    let (root, cfg, _ex, h1) = one_case_project("collision", &config);
    // The tester's red run, then the seal.
    write_junit(&root, "SHOP-TOTAL-001", &h1, true);
    seal_cart(&cfg, &root, false).unwrap();

    // The coder rewrites the expected value to match a bug, and rewords the title until the pin is the same.
    let bent = collide(&root, &SPEC.replacen("the total is $6.00", "the total is $7.00", 1), &h1);
    fs::write(root.join("specs/shop.feature"), &bent).unwrap();
    let ex = examples(&cfg);
    assert_eq!(hash(&ex, "SHOP-TOTAL-001"), h1, "the 16-bit pin collides");
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    let (st, d) = detail(&cfg, &ex, "SHOP-TOTAL-001");
    assert_eq!(st, Status::Stale);
    assert!(d.contains("though the pin @") && d.contains("re-seal"), "{d}");

    // The legitimate path: the tester reviews the test against the edited spec, runs it red, seals again.
    write_junit(&root, "SHOP-TOTAL-001", &h1, true);
    seal_cart(&cfg, &root, false).unwrap();
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);
}

#[test]
fn seal_refuses_a_stale_or_orphaned_case() {
    let (root, cfg, _ex, h1) = one_case_project("seal-stale", CONFIG);
    write_junit(&root, "SHOP-TOTAL-001", "0000", true);
    let e = seal_cart(&cfg, &root, false).unwrap_err();
    assert!(e.contains("pinned @0000") && e.contains(&format!("spec is @{h1}")), "{e}");
    write_junit(&root, "SHOP-GONE-001", &h1, true);
    let e = seal_cart(&cfg, &root, false).unwrap_err();
    assert!(e.contains("SHOP-GONE-001") && e.contains("not in any spec"), "{e}");
    assert!(!manifest_path(&root).exists());
}

#[test]
fn a_file_sealed_without_a_record_of_the_example_is_stale() {
    let (root, cfg, ex, h1) = one_case_project("no-record", CONFIG);
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    let content = fs::read_to_string(root.join("src/cart.test.ts")).unwrap();
    let mut m = Manifest::default();
    m.files.insert("src/cart.test.ts".into(), Entry { sha256: seal::digest(&content), ..Default::default() });
    m.save(&manifest_path(&root)).unwrap();
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Stale);
}

#[test]
fn whitespace_edits_inside_a_sealed_file_are_modified() {
    let (root, cfg, ex, h1) = one_case_project("whitespace", CONFIG);
    let original = "scenario(SHOP_TOTAL_001, 'ab12', (t) => {\n  const [k, v] = line.split(': ');\n  return t.check(v === 'not found');\n});\n";
    fs::write(root.join("src/cart.test.ts"), original).unwrap();
    write_junit(&root, "SHOP-TOTAL-001", &h1, true);
    seal_cart(&cfg, &root, false).unwrap();
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);

    for edited in [
        original.replace("split(': ')", "split(':')"),
        original.replace("'not found'", "'notfound'"),
        original.replace("return t.check", "return\n  t.check"),
    ] {
        fs::write(root.join("src/cart.test.ts"), &edited).unwrap();
        assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Modified, "{edited}");
    }
    // A checkout with CRLF line endings is the same file.
    fs::write(root.join("src/cart.test.ts"), original.replace('\n', "\r\n")).unwrap();
    assert_eq!(at(&statuses(&cfg, &ex), "SHOP-TOTAL-001", "unit"), Status::Pass);
}

/// SHOP-TOTAL-001 in src/cart.test.ts and SHOP-TOTAL-002 in src/two.test.ts, both sealed red, now passing.
fn two_sealed_files(name: &str) -> (PathBuf, Config, String) {
    let (root, cfg, ex, h1) = one_case_project(name, CONFIG);
    let h2 = hash(&ex, "SHOP-TOTAL-002");
    fs::write(root.join("src/two.test.ts"), "scenario(SHOP_TOTAL_002, 'cd34', () => {});\n").unwrap();
    let junit = |failing: bool| {
        let body = if failing { r#"<failure message="not implemented"/>"# } else { "" };
        format!(
            r#"<testsuite><testcase classname="src/cart.test.ts" name="SHOP-TOTAL-001@{h1}: One">{body}</testcase><testcase classname="src/two.test.ts" name="SHOP-TOTAL-002@{h2}: Two">{body}</testcase></testsuite>"#
        )
    };
    fs::write(root.join("reports/junit.xml"), junit(true)).unwrap();
    let files = [PathBuf::from("src/cart.test.ts"), PathBuf::from("src/two.test.ts")];
    let out = seal::seal_files(&cfg, &ex, &files, &manifest_path(&root), false).unwrap();
    assert_eq!(out.sealed.len(), 2);
    fs::write(root.join("reports/junit.xml"), junit(false)).unwrap();
    (root, cfg, h1)
}

/// SPEC without SHOP-TOTAL-002.
fn spec_without_002() -> String {
    let start = SPEC.find("    @SHOP-TOTAL-002").unwrap();
    let end = SPEC.find("    @SHOP-TOTAL-003").unwrap();
    format!("{}{}", &SPEC[..start], &SPEC[end..])
}

fn problems(cfg: &Config) -> Vec<String> {
    gate(cfg, &examples(cfg), None).unwrap().problems
}

#[test]
fn a_deleted_example_and_its_sealed_file_fail_the_gate() {
    let (root, cfg, h1) = two_sealed_files("removed");
    assert!(problems(&cfg).is_empty(), "{:?}", problems(&cfg));

    // The coder deletes the example from the spec and its test file, and reruns the tests.
    fs::write(root.join("specs/shop.feature"), spec_without_002()).unwrap();
    fs::remove_file(root.join("src/two.test.ts")).unwrap();
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    let p = problems(&cfg);
    assert!(p.iter().any(|p| p.contains("src/two.test.ts is sealed but no longer exists") && p.contains("seal --remove")), "{p:?}");

    // The legitimate path: the tester drops the entry, in the protected manifest.
    let removed = seal::remove_files(&cfg, &[PathBuf::from("src/two.test.ts")], &manifest_path(&root)).unwrap();
    assert_eq!(removed, vec!["src/two.test.ts".to_string()]);
    assert!(problems(&cfg).is_empty());
    assert_eq!(at(&statuses(&cfg, &examples(&cfg)), "SHOP-TOTAL-001", "unit"), Status::Pass);
    assert!(seal::remove_files(&cfg, &[PathBuf::from("src/two.test.ts")], &manifest_path(&root)).is_err());
}

#[test]
fn a_deleted_example_whose_sealed_test_remains_fails_the_gate() {
    let (root, cfg, h1) = two_sealed_files("removed-case");
    // The example goes; its sealed file stays untouched.
    fs::write(root.join("specs/shop.feature"), spec_without_002()).unwrap();
    let p = problems(&cfg);
    assert!(p.iter().any(|p| p.contains("src/two.test.ts: sealed case(s) in no spec") && p.contains("SHOP-TOTAL-002@")), "{p:?}");

    // The legitimate path: the tester takes the test out of the file, runs the tests and re-seals.
    fs::write(root.join("src/two.test.ts"), "// nothing left\n").unwrap();
    write_junit(&root, "SHOP-TOTAL-001", &h1, false);
    seal::seal_files(&cfg, &examples(&cfg), &[PathBuf::from("src/two.test.ts")], &manifest_path(&root), false).unwrap();
    assert!(problems(&cfg).is_empty());
}
