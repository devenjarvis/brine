//! `exemplar gate`: every approved example has a passing, current, sealed test
//! at every layer it names.
//!
//! Results come from the exemplar SDKs' records (structured: case, pin, file, step
//! facts) and, as a fallback, JUnit XML whose test names contain `<ID>[row]@<hash>`;
//! see `results`. A test's layer comes from its file, matched against `[[layer]]` globs.
//!
//! The policy on step facts lives here, applied the same way to every SDK:
//! with `require_assertions`, a passing case whose outcome step (a `Then`, and every
//! `And`/`But` after the first `Then`, worked out from the spec) made no assertion is
//! `unasserted`; with `require_values_read`, one whose outcome step left a typed value
//! unread is `unread`. JUnit results carry no step facts, so under either policy a case
//! known only from JUnit gets that status too.
//!
//! Seals come from the manifest (`exemplar.seals.json`, see `seal`): a test file whose
//! digest differs is `modified`; one absent from it is `unsealed` when `require_seal`;
//! a sealed file whose record of the example's full hash differs from the spec's (a
//! reworded spec that kept the 4-character pin) is `stale`. Every manifest entry is
//! checked too, whether or not the results mention it: a sealed file that no longer
//! exists, or a sealed case that is in no spec, is a report-level problem.
//! With `require_red`, a passing case whose `<case>@<hash>` has no recorded failing run
//! (or `--allow-green` waiver) in its file's entry is `unproven`.
//!
//! The latest run itself must hold up too (`results::check_run`): its command exited 0
//! (`[results] require_clean_exit`) and the tree has not changed since it started
//! (`[results] require_current_tree`). Several records for one case and file count
//! together: if any failed, the case is `failing`.

use crate::config::Config;
use crate::resolve::{Resolved, ResolvedStep};
use crate::results::{self, Outcome, TestCase};
use crate::seal::{self, Manifest, SealState};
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
    /// No failing run was recorded when the test was sealed.
    Unproven,
    /// An outcome step made no assertion (`require_assertions`).
    Unasserted,
    /// An outcome step did not read all its typed values (`require_values_read`).
    Unread,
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
    /// The latest `exemplar run`'s ID, when one was recorded.
    pub run: Option<String>,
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

/// `seals`: the manifest to check against; defaults to `exemplar.seals.json` under the root.
pub fn gate(cfg: &Config, examples: &[Resolved], seals: Option<&Path>) -> Result<GateReport, String> {
    let loaded = results::load(cfg)?;
    let tests = &loaded.tests;
    let mut warnings: Vec<Warning> = loaded.warnings.iter().map(|m| Warning { message: m.clone() }).collect();
    if !loaded.any {
        warnings.push(Warning {
            message: format!(
                "no results found (SDK results in {:?}, JUnit {:?}); run the tests first (`exemplar run -- <command>`)",
                cfg.results.dir, cfg.results.junit
            ),
        });
    }

    // case -> layer -> tests that claim it
    let mut claims: BTreeMap<(String, String), Vec<(&TestCase, String)>> = BTreeMap::new();
    let known_cases: BTreeSet<String> = examples.iter().flat_map(|e| e.cases()).collect();
    let mut files_with_cases: BTreeSet<String> = BTreeSet::new();
    for t in tests {
        let case = t.case.clone();
        let Some(layer) = cfg.layer_of(&t.file) else {
            warnings.push(Warning { message: format!("{}: no [[layer]] matches {}", case, t.file) });
            continue;
        };
        if !known_cases.contains(&case) {
            warnings.push(Warning { message: format!("{case} in {} is not in any spec (removed or renamed?)", t.file) });
            continue;
        }
        files_with_cases.insert(t.file.clone());
        claims.entry((case, layer)).or_default().push((t, t.pin.clone()));
    }

    let manifest_path = seals.map(Path::to_path_buf).unwrap_or_else(|| cfg.root.join(seal::MANIFEST_NAME));
    let manifest = Manifest::load(&manifest_path)?;
    let mut seal_states: BTreeMap<String, SealState> = BTreeMap::new();
    for f in &files_with_cases {
        let state = match std::fs::read_to_string(cfg.root.join(f)) {
            Ok(c) => seal::check(manifest.files.get(f), &c),
            Err(_) => SealState::Unsealed,
        };
        seal_states.insert(f.clone(), state);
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
                            (Status::Stale, format!("test is @{old}, spec is @{}: review the test against the spec and re-pin it", ex.hash), Some(list[0].0.file.clone()))
                        } else if let Some((t, _)) = current.iter().find(|(t, _)| t.outcome == Outcome::Failed) {
                            // Records for one case and file that disagree: the failure stands, and says so.
                            let others = current.iter().filter(|(o, _)| o.file == t.file && o.outcome != Outcome::Failed).count();
                            let note = if others > 0 {
                                format!(" ({others} other record(s) for this case in {} did not fail; any failure fails the case)", t.file)
                            } else {
                                String::new()
                            };
                            (Status::Failing, short(&t.message) + &note, Some(t.file.clone()))
                        } else if let Some((t, _)) = current.iter().find(|(t, _)| t.outcome == Outcome::Skipped) {
                            (Status::Skipped, "skipped".into(), Some(t.file.clone()))
                        } else {
                            // Every current test claiming the case, in every file, must hold up.
                            let mut files: Vec<&String> = current.iter().map(|(t, _)| &t.file).collect();
                            files.sort();
                            files.dedup();
                            let key = format!("{case}@{}", ex.hash);
                            let mut verdict = (Status::Pass, String::new(), Some(files[0].clone()));
                            for f in files {
                                let v = match seal_states.get(f) {
                                    Some(SealState::Broken) => {
                                        Some((Status::Modified, "test file changed since the tester sealed it".to_string()))
                                    }
                                    Some(SealState::Unsealed) if cfg.require_seal => {
                                        Some((Status::Unsealed, "test file is not sealed (`exemplar seal`)".to_string()))
                                    }
                                    Some(SealState::Intact) => sealed_text(manifest.files.get(f), ex),
                                    _ => None,
                                }
                                .or_else(|| {
                                    (cfg.require_red && !manifest.files.get(f).is_some_and(|e| e.proven(&key))).then(|| {
                                        (Status::Unproven, "no failing run was recorded when this test was sealed".to_string())
                                    })
                                });
                                // Report the first problem found, files in sorted order.
                                if let Some((st, d)) = v {
                                    if verdict.0 == Status::Pass {
                                        verdict = (st, d, Some(f.clone()));
                                    }
                                }
                            }
                            // Sealed and proven: now the step policy, on every current test.
                            if verdict.0 == Status::Pass {
                                if let Some((st, d, f)) = current.iter().find_map(|(t, _)| {
                                    policy(cfg, case_steps(ex, &case), t).map(|(st, d)| (st, d, t.file.clone()))
                                }) {
                                    verdict = (st, d, Some(f));
                                }
                            }
                            verdict
                        }
                    }
                };
                results.push(CaseResult { case: case.clone(), id: ex.id.clone(), layer: layer.clone(), hash: ex.hash.clone(), status, detail, file });
            }
        }
    }

    let mut problems = manifest_problems(cfg, &manifest, &known_cases);
    if examples.is_empty() {
        let files = cfg.find(&cfg.specs).len();
        problems.push(format!("no examples to check: {files} spec file(s) matched `specs` {:?}", cfg.specs));
    }
    problems.extend(loaded.problems);
    problems.extend(results::check_run(cfg, loaded.run.as_ref()));
    Ok(GateReport { results, warnings, run: loaded.run.map(|r| r.run), examples: examples.len(), problems, lint: vec![] })
}

/// A sealed file's record of an example's text against the spec's: `stale` when
/// the full hash differs (the spec changed, even if its 4-character pin did not)
/// or the file was sealed without a record of it.
fn sealed_text(entry: Option<&seal::Entry>, ex: &Resolved) -> Option<(Status, String)> {
    match entry?.examples.get(&ex.id) {
        Some(h) if *h == ex.full_hash => None,
        Some(h) => Some((
            Status::Stale,
            format!(
                "the spec's text for {} differs from what this file was sealed against (full hash {}…, spec is {}…), \
                 though the pin @{} matches: review the test against the spec, run it red, re-seal",
                ex.id,
                &h[..h.len().min(12)],
                &ex.full_hash[..ex.full_hash.len().min(12)],
                ex.hash
            ),
        )),
        None => Some((Status::Stale, format!("this file was sealed without a record of {}'s text: run the tests red, re-seal", ex.id))),
    }
}

/// Manifest entries the results cannot vouch for: a sealed test file that no
/// longer exists, or a sealed case that is in no spec. Either way a test the
/// tester sealed is gone, which only a manifest change (`exemplar seal`) accepts.
fn manifest_problems(cfg: &Config, manifest: &Manifest, known_cases: &BTreeSet<String>) -> Vec<String> {
    let mut out = vec![];
    for (file, entry) in &manifest.files {
        if !cfg.root.join(file).is_file() {
            out.push(format!(
                "{file} is sealed but no longer exists: restore it, or have the tester drop it (`exemplar seal --remove {file}`)"
            ));
            continue;
        }
        let gone: Vec<&str> = entry
            .cases()
            .filter(|c| !known_cases.contains(c.rsplit_once('@').map_or(c.as_str(), |(case, _)| case)))
            .map(String::as_str)
            .collect();
        if !gone.is_empty() {
            out.push(format!(
                "{file}: sealed case(s) in no spec (removed or renamed?): {}; have the tester re-seal the file (`exemplar seal {file}`)",
                gone.join(", ")
            ));
        }
    }
    out
}

/// The spec's steps for one case: the example's, or its row's.
fn case_steps<'a>(ex: &'a Resolved, case: &str) -> &'a [ResolvedStep] {
    match &ex.rows {
        None => &ex.steps,
        Some(rows) => rows.iter().find(|r| format!("{}{}", ex.id, r.id) == case).map_or(&ex.steps, |r| &r.steps),
    }
}

/// The step policy for a passing test: the first violation, if any.
/// Outcome steps are worked out from the spec, not taken from the SDK.
fn policy(cfg: &Config, spec: &[ResolvedStep], t: &TestCase) -> Option<(Status, String)> {
    if !cfg.require_assertions && !cfg.require_values_read {
        return None;
    }
    let first = if cfg.require_assertions { Status::Unasserted } else { Status::Unread };
    let Some(facts) = &t.steps else {
        return Some((first, format!("no step facts: {} is JUnit, not an exemplar SDK's results", t.source)));
    };
    let mut seen_then = false;
    let outcome: Vec<bool> = spec
        .iter()
        .map(|s| {
            seen_then |= s.keyword == "Then";
            seen_then
        })
        .collect();
    let label = |i: usize| format!("{} {}", spec[i].keyword.to_uppercase(), spec[i].text);
    if cfg.require_assertions {
        for (i, _) in spec.iter().enumerate().filter(|(i, _)| outcome[*i]) {
            match facts.iter().find(|f| f.index == i) {
                None => return Some((Status::Unasserted, format!("{}: not reported by the SDK", label(i)))),
                Some(f) if f.assertions.is_none() => {
                    return Some((Status::Unasserted, format!("{}: the SDK could not count its assertions", label(i))))
                }
                Some(f) if f.assertions == Some(0) => return Some((Status::Unasserted, format!("{}: made no assertion", label(i)))),
                Some(_) => {}
            }
        }
    }
    if cfg.require_values_read {
        for (i, s) in spec.iter().enumerate().filter(|(i, _)| outcome[*i]) {
            let Some(f) = facts.iter().find(|f| f.index == i) else {
                return Some((Status::Unread, format!("{}: not reported by the SDK", label(i))));
            };
            if f.values != s.values.len() {
                return Some((Status::Unread, format!("{}: the SDK reported {} value(s), the spec has {}", label(i), f.values, s.values.len())));
            }
            let unread: Vec<String> = (0..s.values.len())
                .filter(|v| !f.values_read.contains(v))
                .map(|v| format!("value {v} ({})", value_text(&s.values[v])))
                .collect();
            if !unread.is_empty() {
                return Some((Status::Unread, format!("{}: never read {}", label(i), unread.join(", "))));
            }
        }
    }
    None
}

fn value_text(v: &crate::values::Value) -> String {
    use crate::values::Value;
    match v {
        Value::String(s) => format!("{s:?}"),
        Value::Money(c) => format!("money {c}"),
        Value::Date(d) => format!("date {d}"),
        Value::Time(t) => format!("time {t}"),
        Value::Number(n) => format!("{n}"),
    }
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
    if let Some(run) = &report.run {
        out.push_str(&format!("  run   {run} (latest `exemplar run`)\n"));
    }
    let total = by_example.len();
    out.push_str(&format!(
        "\n{ok_examples} of {total} example-layer pairs pass; {problems} case(s) need work across {} examples.\n",
        report.examples
    ));
    out
}

pub fn write_json(report: &GateReport, path: &Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(report).unwrap())
}
