//! `exemplar gate`: every approved example has a passing, current, sealed test
//! at every layer it names.
//!
//! Tests are found in JUnit XML (any runner writes it). A test counts for a case
//! when its name contains `<ID>[row]@<hash>`, e.g. `PICK-LEAD-001a@edbb: ...`.
//! Its layer comes from its file, matched against `[[layer]]` globs.

use crate::config::Config;
use crate::resolve::Resolved;
use crate::seal::{self, SealState};
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Missing,
    Failing,
    Skipped,
    Stale,
    Modified,
    Unsealed,
}

impl Status {
    pub fn ok(&self) -> bool {
        *self == Status::Pass
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CaseResult {
    pub case: String,
    pub id: String,
    pub layer: String,
    pub hash: String,
    pub status: Status,
    pub detail: String,
    pub file: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Warning {
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GateReport {
    pub results: Vec<CaseResult>,
    pub warnings: Vec<Warning>,
    pub examples: usize,
    /// Failures that are not about one case (no specs, no examples).
    pub problems: Vec<String>,
    /// Lint findings, attached by the caller (the CLI runs lint first). Errors fail the gate.
    pub lint: Vec<crate::lint::Finding>,
}

impl GateReport {
    pub fn lint_errors(&self) -> usize {
        self.lint.iter().filter(|f| f.severity == crate::lint::Severity::Error).count()
    }

    pub fn passed(&self) -> bool {
        self.problems.is_empty() && self.lint_errors() == 0 && self.examples > 0 && self.results.iter().all(|r| r.status.ok())
    }
}

#[derive(Debug, Clone)]
struct TestCase {
    name: String,
    file: String,
    outcome: Outcome,
    message: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Outcome {
    Passed,
    Failed,
    Skipped,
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

pub fn gate(cfg: &Config, examples: &[Resolved]) -> Result<GateReport, String> {
    let name_re = Regex::new(r"\b([A-Z][A-Z0-9]*(?:-[A-Z0-9]+)*-\d{3,})([a-z]*)@([0-9a-f]{4})\b").unwrap();
    let candidates: Vec<String> = cfg
        .find(&cfg.layers.iter().flat_map(|l| l.tests.clone()).collect::<Vec<_>>())
        .iter()
        .map(|p| cfg.rel(p))
        .collect();

    let mut tests: Vec<TestCase> = vec![];
    let junit_files = cfg.find(&cfg.results.junit);
    let mut warnings = vec![];
    if junit_files.is_empty() {
        warnings.push(Warning { message: format!("no JUnit results found for {:?}; run the tests first", cfg.results.junit) });
    }
    for jf in &junit_files {
        let base = cfg.results.base.get(&cfg.rel(jf)).map(String::as_str);
        let xml = std::fs::read_to_string(jf).map_err(|e| format!("{}: {e}", jf.display()))?;
        for (name, file, outcome, message) in parse_junit(&xml).map_err(|e| format!("{}: {e}", jf.display()))? {
            tests.push(TestCase { name, file: resolve_file(cfg, &candidates, &file, base), outcome, message });
        }
    }

    // case -> layer -> tests that claim it
    let mut claims: BTreeMap<(String, String), Vec<(&TestCase, String)>> = BTreeMap::new();
    let known_cases: BTreeSet<String> = examples.iter().flat_map(|e| e.cases()).collect();
    let mut files_with_cases: BTreeSet<String> = BTreeSet::new();
    for t in &tests {
        for c in name_re.captures_iter(&t.name) {
            let case = format!("{}{}", &c[1], &c[2]);
            let Some(layer) = cfg.layer_of(&t.file) else {
                warnings.push(Warning { message: format!("{}: no [[layer]] matches {}", case, t.file) });
                continue;
            };
            if !known_cases.contains(&case) {
                warnings.push(Warning { message: format!("{case} in {} is not in any spec (removed or renamed?)", t.file) });
                continue;
            }
            files_with_cases.insert(t.file.clone());
            claims.entry((case, layer)).or_default().push((t, c[3].to_string()));
        }
    }

    let mut seals: BTreeMap<String, SealState> = BTreeMap::new();
    for f in &files_with_cases {
        let state = std::fs::read_to_string(cfg.root.join(f)).map(|c| seal::check(&c)).unwrap_or(SealState::Unsealed);
        seals.insert(f.clone(), state);
    }

    let mut results = vec![];
    for ex in examples {
        for case in ex.cases() {
            for layer in &ex.layers {
                let found = claims.get(&(case.clone(), layer.clone()));
                let (status, detail, file) = match found {
                    None => (Status::Missing, "no test".to_string(), None),
                    Some(list) => {
                        let current: Vec<&(&TestCase, String)> = list.iter().filter(|(_, h)| *h == ex.hash).collect();
                        if current.is_empty() {
                            let old = list[0].1.clone();
                            (Status::Stale, format!("test is @{old}, spec is @{}: regenerate", ex.hash), Some(list[0].0.file.clone()))
                        } else if let Some((t, _)) = current.iter().find(|(t, _)| t.outcome == Outcome::Failed) {
                            (Status::Failing, short(&t.message), Some(t.file.clone()))
                        } else if let Some((t, _)) = current.iter().find(|(t, _)| t.outcome == Outcome::Skipped) {
                            (Status::Skipped, "skipped".into(), Some(t.file.clone()))
                        } else {
                            let t = current[0].0;
                            match seals.get(&t.file) {
                                Some(SealState::Broken) => {
                                    (Status::Modified, "test file changed since the tester sealed it".into(), Some(t.file.clone()))
                                }
                                Some(SealState::Unsealed) if cfg.require_seal => {
                                    (Status::Unsealed, "test file is not sealed (`exemplar seal`)".into(), Some(t.file.clone()))
                                }
                                _ => (Status::Pass, String::new(), Some(t.file.clone())),
                            }
                        }
                    }
                };
                results.push(CaseResult { case: case.clone(), id: ex.id.clone(), layer: layer.clone(), hash: ex.hash.clone(), status, detail, file });
            }
        }
    }

    let mut problems = vec![];
    if examples.is_empty() {
        let files = cfg.find(&cfg.specs).len();
        problems.push(format!("no examples to check: {files} spec file(s) matched `specs` {:?}", cfg.specs));
    }
    Ok(GateReport { results, warnings, examples: examples.len(), problems, lint: vec![] })
}

/// One line of a failure message: whitespace collapsed, the SDK's step trail dropped, cut at 160 chars.
fn short(message: &str) -> String {
    let mut s = message.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(i) = s.find(" ok GIVEN").or_else(|| s.find(" FAIL GIVEN")) {
        s.truncate(i);
    }
    if s.chars().count() > 160 {
        s = s.chars().take(159).collect::<String>() + "…";
    }
    s
}

/// Human-readable report: problems first, grouped by example.
pub fn render(report: &GateReport) -> String {
    let mut out = String::new();
    for f in &report.lint {
        out.push_str(&format!("  lint  {f}\n"));
    }
    for p in &report.problems {
        out.push_str(&format!("  FAIL  {p}\n"));
    }
    if report.lint_errors() > 0 {
        out.push_str(&format!("  FAIL  lint: {} error(s); fix them (`exemplar lint`)\n", report.lint_errors()));
    }
    let mut by_example: BTreeMap<(String, String), Vec<&CaseResult>> = BTreeMap::new();
    for r in &report.results {
        by_example.entry((r.id.clone(), r.layer.clone())).or_default().push(r);
    }
    let mut ok_examples = 0;
    let mut problems = 0;
    for ((id, layer), rs) in &by_example {
        let bad: Vec<&&CaseResult> = rs.iter().filter(|r| !r.status.ok()).collect();
        if bad.is_empty() {
            ok_examples += 1;
            out.push_str(&format!("  ok    {id}@{} ({layer})\n", rs[0].hash));
            continue;
        }
        for r in bad {
            problems += 1;
            let status = format!("{:?}", r.status).to_lowercase();
            let detail = if r.detail.is_empty() { String::new() } else { format!(": {}", r.detail) };
            out.push_str(&format!("  FAIL  {}@{} ({}) {status}{detail}\n", r.case, r.hash, r.layer));
        }
    }
    for w in &report.warnings {
        out.push_str(&format!("  warn  {}\n", w.message));
    }
    let total = by_example.len();
    out.push_str(&format!(
        "\n{ok_examples} of {total} example-layer pairs pass; {problems} case(s) need work across {} examples.\n",
        report.examples
    ));
    out
}

pub fn write_json(report: &GateReport, path: &Path) -> std::io::Result<()> {
    std::fs::write(path, serde_json::to_string_pretty(report).unwrap())
}
