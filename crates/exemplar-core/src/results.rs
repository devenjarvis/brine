//! Test results, shared by `exemplar gate` and `exemplar seal`.
//!
//! Two sources:
//!
//! - **SDK records** (preferred). Each exemplar SDK writes one JSON object per
//!   line (JSONL) per case it ran, with structured fields: the case, its pin,
//!   its root-relative test file, the outcome, and per-step facts (assertions
//!   made, values the step has, values it read). See [`Record`].
//!   `exemplar run -- <command>` gives each run a fresh directory and an ID
//!   (`EXEMPLAR_RESULTS_DIR`, `EXEMPLAR_RUN_ID`) and records it as the latest
//!   in `<results dir>/latest.json`.
//! - **JUnit XML** (fallback, for tests that do not use an SDK). A test counts
//!   for a case when its name contains `<ID>[row]@<hash>`, e.g.
//!   `PICK-LEAD-001a@edbb: ...`. Its file is resolved onto a root-relative path.
//!
//! How they combine: a JUnit test that claims a case in a file the SDK
//! records already report for that case is dropped (it is the same test,
//! reported twice); every other result counts. SDK records from the latest
//! run and loose ones (written with `EXEMPLAR_RESULTS_DIR` set by hand) are
//! merged per (case, file): the newer group wins. With `[results]
//! require_run`, only the latest run counts: loose records, records carrying
//! another run ID, and JUnit files older than the run are ignored.

use crate::config::Config;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The `version` every record carries.
pub const VERSION: u32 = 1;
/// The `version` of `latest.json` (2 added `tree`).
pub const RUN_VERSION: u32 = 2;
/// The latest run's manifest, in the results directory.
pub const LATEST: &str = "latest.json";
/// Where `exemplar run` puts each run's directory, under the results directory.
pub const RUNS: &str = "runs";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Passed,
    Failed,
    Skipped,
}

/// Facts about one step that ran.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepFacts {
    /// Position in the case's steps, from 0.
    pub index: usize,
    /// `Given`, `When`, `Then`, `And` or `But`.
    pub keyword: String,
    /// `passed` or `failed`.
    pub outcome: Outcome,
    /// The SDK's view: a `Then`, or an `And`/`But` after the first `Then`.
    /// The gate works this out from the spec itself; this is for readers.
    pub outcome_step: bool,
    /// Assertions the step made; `null` when the SDK could not tell.
    pub assertions: Option<u64>,
    /// How many typed values the step has.
    pub values: usize,
    /// Which of them (by index) the test read.
    pub values_read: Vec<usize>,
}

/// One case, as an SDK reports it: one line of a `.jsonl` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub version: u32,
    /// `EXEMPLAR_RUN_ID` when the SDK ran under `exemplar run`, else `null`.
    pub run: Option<String>,
    /// Which SDK wrote it, e.g. `exemplar-test 0.1.0`.
    pub sdk: String,
    /// The example ID plus the row ID: `PICK-LEAD-001a`.
    pub case: String,
    pub example: String,
    pub row: Option<String>,
    /// The hash the test pinned.
    pub pin: String,
    pub title: String,
    /// Root-relative path of the test file, `/` separators.
    pub file: String,
    pub outcome: Outcome,
    #[serde(default)]
    pub message: String,
    /// When the case finished, in milliseconds since the Unix epoch.
    pub at: u64,
    /// The steps that ran, in order. Empty when the case failed before any ran (a stale pin, steps out of order).
    #[serde(default)]
    pub steps: Vec<StepFacts>,
}

/// `<results dir>/latest.json`, written by `exemplar run` when its command exits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunManifest {
    pub version: u32,
    pub run: String,
    /// The run's directory, relative to the results directory: `runs/<run>`.
    pub dir: String,
    pub command: Vec<String>,
    /// Milliseconds since the Unix epoch.
    pub started: u64,
    pub finished: u64,
    /// The command's exit code; `null` if a signal ended it.
    pub exit_code: Option<i32>,
    /// The tree when the run started (see `tree`); `null` if it could not be read.
    pub tree: Option<crate::tree::Fingerprint>,
}

/// One test's result for one case, from either source.
#[derive(Debug, Clone)]
pub struct TestCase {
    pub case: String,
    /// The hash the test pinned.
    pub pin: String,
    /// Root-relative path of the test file.
    pub file: String,
    pub outcome: Outcome,
    pub message: String,
    /// Per-step facts: `None` for JUnit, which has none.
    pub steps: Option<Vec<StepFacts>>,
    /// The results file it came from, root-relative.
    pub source: String,
    /// When it finished (SDK records only), in milliseconds since the Unix epoch.
    pub at: Option<u64>,
}

/// Everything `load` found.
#[derive(Debug, Default)]
pub struct Loaded {
    pub tests: Vec<TestCase>,
    /// The latest `exemplar run`, if one was recorded.
    pub run: Option<RunManifest>,
    /// Whether any results file (SDK or JUnit) was read.
    pub any: bool,
    pub warnings: Vec<String>,
    /// Failures that make the results unusable (`require_run` with no run).
    pub problems: Vec<String>,
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// A new run ID: milliseconds since the epoch and the process ID, `1764324915123-4242`.
/// IDs sort by time (until the year 2286).
pub fn new_run_id() -> String {
    format!("{}-{}", now_ms(), std::process::id())
}

/// Write `content` to `path` through a temporary file in the same directory, then rename.
pub fn write_atomic(path: &Path, content: &str) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, path)
}

/// The results directory (`[results] dir`), absolute.
pub fn results_dir(cfg: &Config) -> PathBuf {
    cfg.root.join(&cfg.results.dir)
}

/// The latest run's manifest, if `exemplar run` recorded one.
pub fn latest_run(cfg: &Config) -> Result<Option<RunManifest>, String> {
    let path = results_dir(cfg).join(LATEST);
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    // Check the version first, so an old manifest says so rather than naming a missing field.
    let version = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v["version"].as_u64());
    if let Some(v) = version.filter(|v| *v != u64::from(RUN_VERSION)) {
        return Err(format!(
            "{}: version {v} is not supported (expected {RUN_VERSION}); run the tests again with `exemplar run -- <command>`",
            path.display()
        ));
    }
    let m: RunManifest = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(m))
}

/// Parse a `.jsonl` file of records. `name` is used in errors. Blank lines are allowed.
pub fn parse_records(text: &str, name: &str) -> Result<Vec<Record>, String> {
    let mut out = vec![];
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let at = format!("{name}:{}", i + 1);
        let r: Record = serde_json::from_str(line).map_err(|e| format!("{at}: {e}"))?;
        if r.version != VERSION {
            return Err(format!("{at}: version {} is not supported (expected {VERSION})", r.version));
        }
        let expected = format!("{}{}", r.example, r.row.as_deref().unwrap_or(""));
        if r.case != expected {
            return Err(format!("{at}: case `{}` is not example `{}` plus row {:?}", r.case, r.example, r.row));
        }
        out.push(r);
    }
    Ok(out)
}

/// Case claims inside a JUnit test name: `(case, hash)`, e.g. `("PICK-LEAD-001a", "edbb")`.
pub fn claims(name: &str) -> Vec<(String, String)> {
    let re = Regex::new(r"\b([A-Z][A-Z0-9]*(?:-[A-Z0-9]+)*-\d{3,})([a-z]*)@([0-9a-f]{4})\b").unwrap();
    re.captures_iter(name).map(|c| (format!("{}{}", &c[1], &c[2]), c[3].to_string())).collect()
}

fn parse_junit(xml: &str) -> Result<Vec<(String, String, Outcome, String)>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let mut out = vec![];
    for tc in doc.descendants().filter(|n| n.has_tag_name("testcase")) {
        let name = tc.attribute("name").unwrap_or("").to_string();
        let suite_name = tc.parent().and_then(|p| p.attribute("name")).unwrap_or("");
        let file = tc.attribute("file").or(tc.attribute("classname")).unwrap_or(suite_name).to_string();
        let mut outcome = Outcome::Passed;
        let mut message = String::new();
        for c in tc.children().filter(|c| c.is_element()) {
            match c.tag_name().name() {
                "failure" | "error" => {
                    outcome = Outcome::Failed;
                    message = c.attribute("message").map(String::from).unwrap_or_else(|| c.text().unwrap_or("").to_string());
                }
                "skipped" => outcome = Outcome::Skipped,
                _ => {}
            }
        }
        out.push((name, file, outcome, message));
    }
    Ok(out)
}

/// Map a JUnit file name onto a root-relative test file: as-is when it exists,
/// else the one candidate file whose path ends with it (runners in a
/// sub-package report paths relative to that package).
fn resolve_file(cfg: &Config, candidates: &[String], file: &str, base: Option<&str>) -> String {
    let f = file.trim_start_matches("./").replace('\\', "/");
    if let Some(b) = base {
        return format!("{}/{f}", b.trim_end_matches('/'));
    }
    if cfg.root.join(&f).is_file() {
        return f;
    }
    let matches: Vec<&String> = candidates.iter().filter(|c| c.ends_with(&format!("/{f}")) || **c == f).collect();
    if matches.len() == 1 {
        return matches[0].clone();
    }
    f
}

/// An SDK's file field, root-relative: SDKs write it so, but an absolute path under the root is accepted.
fn sdk_file(cfg: &Config, file: &str) -> String {
    let p = Path::new(file);
    if p.is_absolute() {
        return cfg.rel(p);
    }
    file.trim_start_matches("./").replace('\\', "/")
}

/// The `.jsonl` files directly in `dir`, sorted.
fn jsonl_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    if !dir.is_dir() {
        return Ok(vec![]);
    }
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    out.sort();
    Ok(out)
}

/// Records with the root-relative file each came from, and the files that hold none.
type Read = (Vec<(Record, String)>, Vec<String>);

/// The records in `files`, and the files that hold none (empty, or cut off before the first line).
fn read_records(cfg: &Config, files: &[PathBuf]) -> Result<Read, String> {
    let (mut out, mut empty) = (vec![], vec![]);
    for f in files {
        let rel = cfg.rel(f);
        let text = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let records = parse_records(&text, &rel)?;
        if records.is_empty() {
            empty.push(rel.clone());
        }
        out.extend(records.into_iter().map(|r| (r, rel.clone())));
    }
    Ok((out, empty))
}

fn empty_file(rel: &str) -> String {
    format!("{rel}: no records (empty, or cut off: was a test process killed while writing?); its case shows as missing")
}

fn to_test(cfg: &Config, r: Record, source: String) -> TestCase {
    TestCase {
        case: r.case,
        pin: r.pin,
        file: sdk_file(cfg, &r.file),
        outcome: r.outcome,
        message: r.message,
        steps: Some(r.steps),
        source,
        at: Some(r.at),
    }
}

/// Every result the gate and seal may use, by the rules in the module docs.
pub fn load(cfg: &Config) -> Result<Loaded, String> {
    let mut out = Loaded::default();
    let dir = results_dir(cfg);
    out.run = latest_run(cfg)?;
    let require_run = cfg.results.require_run;
    if require_run && out.run.is_none() {
        out.problems.push(format!(
            "no `exemplar run` recorded in {} (`[results] require_run`): run the tests with `exemplar run -- <command>`",
            cfg.rel(&dir)
        ));
    }

    // SDK records: the latest run's, and (unless require_run) loose ones.
    let mut from_run: Vec<TestCase> = vec![];
    if let Some(run) = &out.run {
        let files = jsonl_files(&dir.join(&run.dir))?;
        out.any |= !files.is_empty();
        if files.is_empty() {
            out.warnings.push(format!("the latest run ({}) wrote no SDK results", run.run));
        }
        let (records, empty) = read_records(cfg, &files)?;
        for rel in empty {
            // Under require_run the run is all there is, so a lost record fails it.
            if require_run {
                out.problems.push(empty_file(&rel));
            } else {
                out.warnings.push(empty_file(&rel));
            }
        }
        for (r, source) in records {
            if r.run.as_deref() != Some(run.run.as_str()) {
                out.warnings.push(format!(
                    "{source}: {} is from run {:?}, not the latest run {}; ignored",
                    r.case,
                    r.run.as_deref().unwrap_or("(none)"),
                    run.run
                ));
                continue;
            }
            from_run.push(to_test(cfg, r, source));
        }
    }
    let mut loose: Vec<TestCase> = vec![];
    let loose_files = jsonl_files(&dir)?;
    if require_run {
        if !loose_files.is_empty() {
            out.warnings.push(format!(
                "{} SDK results file(s) in {} are not from an `exemplar run`; ignored (`require_run`)",
                loose_files.len(),
                cfg.rel(&dir)
            ));
        }
    } else {
        out.any |= !loose_files.is_empty();
        let (records, empty) = read_records(cfg, &loose_files)?;
        out.warnings.extend(empty.iter().map(|rel| empty_file(rel)));
        loose = records.into_iter().map(|(r, s)| to_test(cfg, r, s)).collect();
    }
    let mut sdk = merge_newest(from_run, loose);
    let sdk_keys: BTreeSet<(String, String)> = sdk.iter().map(|t| (t.case.clone(), t.file.clone())).collect();

    // JUnit fallback.
    let candidates: Vec<String> = cfg
        .find(&cfg.layers.iter().flat_map(|l| l.tests.clone()).collect::<Vec<_>>())
        .iter()
        .map(|p| cfg.rel(p))
        .collect();
    for jf in cfg.find(&cfg.results.junit) {
        let rel = cfg.rel(jf.as_path());
        if require_run {
            let Some(run) = &out.run else { continue };
            let modified = std::fs::metadata(&jf)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            if modified < run.started {
                out.warnings.push(format!("{rel}: older than the latest run ({}); ignored (`require_run`)", run.run));
                continue;
            }
        }
        out.any = true;
        let base = cfg.results.base.get(&rel).map(String::as_str);
        let xml = std::fs::read_to_string(&jf).map_err(|e| format!("{}: {e}", jf.display()))?;
        for (name, file, outcome, message) in parse_junit(&xml).map_err(|e| format!("{}: {e}", jf.display()))? {
            let file = resolve_file(cfg, &candidates, &file, base);
            for (case, pin) in claims(&name) {
                if sdk_keys.contains(&(case.clone(), file.clone())) {
                    continue;
                }
                out.tests.push(TestCase {
                    case,
                    pin,
                    file: file.clone(),
                    outcome,
                    message: message.clone(),
                    steps: None,
                    source: rel.clone(),
                    at: None,
                });
            }
        }
    }
    sdk.append(&mut out.tests);
    out.tests = sdk;
    Ok(out)
}

/// The gate's checks on the latest run itself: its command exited 0 (`require_clean_exit`)
/// and the tree is as it was when it started (`require_current_tree`). Seal does not use
/// these: it needs red runs, which exit non-zero.
pub fn check_run(cfg: &Config, run: Option<&RunManifest>) -> Vec<String> {
    let Some(run) = run else { return vec![] };
    let mut out = vec![];
    let again = format!("run the tests again (`exemplar run -- {}`)", run.command.join(" "));
    if cfg.results.require_clean_exit && run.exit_code != Some(0) {
        let how = match run.exit_code {
            Some(c) => format!("exited with code {c}"),
            None => "was ended by a signal".to_string(),
        };
        out.push(format!(
            "the latest run ({}) {how}: its command must exit 0 to pass the gate (`[results] require_clean_exit`)",
            run.run
        ));
    }
    if cfg.results.require_current_tree {
        match (&run.tree, crate::tree::scan(cfg)) {
            (_, Err(e)) => out.push(format!("could not fingerprint the tree to compare with the latest run ({}): {e}", run.run)),
            (None, _) => out.push(format!(
                "the latest run ({}) recorded no tree fingerprint, so its results may not be this tree's: {again}",
                run.run
            )),
            (Some(fp), Ok(now)) if now.fingerprint() != *fp => {
                let changed = crate::tree::load(&results_dir(cfg).join(&run.dir)).map(|before| before.changed(&now)).unwrap_or_default();
                let which = match changed.len() {
                    0 => String::new(),
                    n if n <= 5 => format!(": {}", changed.join(", ")),
                    n => format!(": {} and {} more", changed[..5].join(", "), n - 5),
                };
                out.push(format!(
                    "the tree changed since the latest run ({}) started{which}; its results are not this tree's: {again} (`[results] require_current_tree`)",
                    run.run
                ));
            }
            _ => {}
        }
    }
    out
}

/// Merge the run's records with loose ones: for each (case, file) both report, keep the group
/// that finished last. Within a group every record counts (two tests may claim one case).
fn merge_newest(run: Vec<TestCase>, loose: Vec<TestCase>) -> Vec<TestCase> {
    let newest = |tests: &[TestCase]| {
        let mut m: BTreeMap<(String, String), u64> = BTreeMap::new();
        for t in tests {
            let e = m.entry((t.case.clone(), t.file.clone())).or_insert(0);
            *e = (*e).max(t.at.unwrap_or(0));
        }
        m
    };
    let (run_at, loose_at) = (newest(&run), newest(&loose));
    let key = |t: &TestCase| (t.case.clone(), t.file.clone());
    let mut out: Vec<TestCase> = run.into_iter().filter(|t| loose_at.get(&key(t)).is_none_or(|l| run_at[&key(t)] >= *l)).collect();
    out.extend(loose.into_iter().filter(|t| run_at.get(&key(t)).is_none_or(|r| loose_at[&key(t)] > *r)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(case: &str, example: &str, row: Option<&str>) -> String {
        serde_json::json!({
            "version": 1, "run": null, "sdk": "t", "case": case, "example": example, "row": row,
            "pin": "abcd", "title": "T", "file": "a.rs", "outcome": "passed", "at": 1,
            "steps": [{"index": 0, "keyword": "Then", "outcome": "passed", "outcome_step": true,
                       "assertions": 1, "values": 2, "values_read": [1]}]
        })
        .to_string()
    }

    #[test]
    fn parses_records_and_checks_them() {
        let rs = parse_records(&format!("{}\n\n{}\n", line("A-B-001", "A-B-001", None), line("A-B-002a", "A-B-002", Some("a"))), "f").unwrap();
        assert_eq!(rs.len(), 2);
        assert_eq!(rs[1].row.as_deref(), Some("a"));
        assert_eq!(rs[0].steps[0].values_read, vec![1]);
        let e = parse_records(&line("A-B-001b", "A-B-001", None), "f").unwrap_err();
        assert!(e.starts_with("f:1: case `A-B-001b`"), "{e}");
        let e = parse_records(&line("A-B-001", "A-B-001", None).replace("\"version\":1", "\"version\":2"), "f").unwrap_err();
        assert!(e.contains("version 2"), "{e}");
        let e = parse_records(&line("A-B-001", "A-B-001", None).replace("\"pin\"", "\"bogus\":1,\"pin\""), "f").unwrap_err();
        assert!(e.contains("bogus"), "{e}");
    }

    #[test]
    fn run_ids_sort_by_time() {
        let a = new_run_id();
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(new_run_id() > a);
    }
}
