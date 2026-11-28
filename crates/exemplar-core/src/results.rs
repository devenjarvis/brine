//! JUnit results, shared by `exemplar gate` and `exemplar seal`.
//!
//! A test counts for a case when its name contains `<ID>[row]@<hash>`, e.g.
//! `PICK-LEAD-001a@edbb: ...`. Its file is resolved onto a root-relative path.

use crate::config::Config;
use regex::Regex;

#[derive(Debug, Clone)]
pub struct TestCase {
    pub name: String,
    /// Root-relative path of the test file.
    pub file: String,
    pub outcome: Outcome,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    Passed,
    Failed,
    Skipped,
}

/// Case claims inside a test name: `(case, hash)`, e.g. `("PICK-LEAD-001a", "edbb")`.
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

/// Every test in the configured JUnit files, plus whether any JUnit file was found.
pub fn load(cfg: &Config) -> Result<(Vec<TestCase>, bool), String> {
    let candidates: Vec<String> = cfg
        .find(&cfg.layers.iter().flat_map(|l| l.tests.clone()).collect::<Vec<_>>())
        .iter()
        .map(|p| cfg.rel(p))
        .collect();
    let junit_files = cfg.find(&cfg.results.junit);
    let mut tests = vec![];
    for jf in &junit_files {
        let base = cfg.results.base.get(&cfg.rel(jf)).map(String::as_str);
        let xml = std::fs::read_to_string(jf).map_err(|e| format!("{}: {e}", jf.display()))?;
        for (name, file, outcome, message) in parse_junit(&xml).map_err(|e| format!("{}: {e}", jf.display()))? {
            tests.push(TestCase { name, file: resolve_file(cfg, &candidates, &file, base), outcome, message });
        }
    }
    Ok((tests, !junit_files.is_empty()))
}
