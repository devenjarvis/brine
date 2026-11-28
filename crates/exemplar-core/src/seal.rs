//! The seal manifest, `exemplar.seals.json` at the project root.
//!
//! `exemplar seal` records, for each finished test file, the SHA-256 of its
//! content with whitespace removed (so a formatter's re-indent doesn't break
//! it, but format before sealing: quote or comma changes do). The gate compares
//! the files on disk with the manifest and reports a difference as `modified`.
//! No line of a test file is ever excluded from the digest.
//!
//! The manifest lives outside the test files so a team can guard that one file
//! (CODEOWNERS, branch protection) and CI can supply it from a trusted ref.
//!
//! The manifest also carries the red run: at seal time every case in the file
//! must have been failing (the tester proved the test fails without the
//! implementation). Those cases are listed as `red` (`<case>@<hash>`); cases
//! sealed on purpose while passing are listed as `green` (`--allow-green`).
//!
//! ```json
//! {
//!   "version": 1,
//!   "files": {
//!     "src/cart.test.ts": {
//!       "sha256": "...",
//!       "red": ["SHOP-TOTAL-001@ab12"],
//!       "green": ["SHOP-TOTAL-002@cd34"]
//!     }
//!   }
//! }
//! ```
//!
//! (`green` is omitted when empty; `files` keys are sorted.)

use crate::config::Config;
use crate::results::{self, Outcome};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const MANIFEST_NAME: &str = "exemplar.seals.json";

/// Full SHA-256 (hex) of the content with all whitespace removed.
pub fn digest(content: &str) -> String {
    let body: String = content.chars().filter(|c| !c.is_whitespace()).collect();
    Sha256::digest(body.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub sha256: String,
    /// `<case>@<hash>` of cases that were failing when the file was sealed.
    #[serde(default)]
    pub red: Vec<String>,
    /// `<case>@<hash>` of cases sealed while passing, on purpose (`--allow-green`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub green: Vec<String>,
}

impl Entry {
    pub fn proven(&self, case_at_hash: &str) -> bool {
        self.red.iter().chain(&self.green).any(|c| c == case_at_hash)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    /// Root-relative path -> entry. Sorted, so diffs are stable.
    pub files: BTreeMap<String, Entry>,
}

impl Default for Manifest {
    fn default() -> Self {
        Manifest { version: 1, files: BTreeMap::new() }
    }
}

impl Manifest {
    /// An absent file is an empty manifest; an unreadable or malformed one is an error.
    pub fn load(path: &Path) -> Result<Manifest, String> {
        if !path.exists() {
            return Ok(Manifest::default());
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn to_json(&self) -> String {
        let mut s = serde_json::to_string_pretty(self).unwrap();
        s.push('\n');
        s
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        std::fs::write(path, self.to_json()).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SealState {
    Unsealed,
    Intact,
    Broken,
}

/// Compare file content with its manifest entry.
pub fn check(entry: Option<&Entry>, content: &str) -> SealState {
    match entry {
        None => SealState::Unsealed,
        Some(e) if e.sha256 == digest(content) => SealState::Intact,
        Some(_) => SealState::Broken,
    }
}

#[derive(Debug, Default)]
pub struct SealOutcome {
    /// Files sealed: root-relative path and its entry.
    pub sealed: Vec<(String, Entry)>,
    /// Files refused: path and the green case names that blocked them.
    pub refused: Vec<(String, Vec<String>)>,
    pub warnings: Vec<String>,
}

/// Seal `files` into the manifest at `manifest_path`. Files with green cases are
/// refused (and left out of the manifest) unless `allow_green`.
pub fn seal_files(cfg: &Config, files: &[PathBuf], manifest_path: &Path, allow_green: bool) -> Result<SealOutcome, String> {
    let loaded = results::load(cfg)?;
    if !loaded.problems.is_empty() {
        return Err(loaded.problems.join("\n"));
    }
    let (tests, any_results) = (loaded.tests, loaded.any);
    if !any_results && !allow_green {
        return Err(format!(
            "no results found (SDK results in {:?}, JUnit {:?}): run the tests first with `exemplar run -- <command>` \
             (they must fail before the implementation exists), or pass --allow-green",
            cfg.results.dir, cfg.results.junit
        ));
    }
    let mut manifest = Manifest::load(manifest_path)?;
    let mut out = SealOutcome { warnings: loaded.warnings, ..Default::default() };
    for f in files {
        let p = if f.is_absolute() { f.clone() } else { cfg.root.join(f) };
        let content = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let rel = cfg.rel(&p);
        // case@hash -> whether any result for it was red
        let mut cases: BTreeMap<String, bool> = BTreeMap::new();
        for t in tests.iter().filter(|t| t.file == rel) {
            let red = cases.entry(format!("{}@{}", t.case, t.pin)).or_insert(false);
            *red |= t.outcome == Outcome::Failed;
        }
        if cases.is_empty() && any_results {
            out.warnings.push(format!("{rel}: no test cases for this file in the results; nothing recorded as red"));
        }
        let red: BTreeSet<String> = cases.iter().filter(|(_, r)| **r).map(|(c, _)| c.clone()).collect();
        let green: BTreeSet<String> = cases.iter().filter(|(_, r)| !**r).map(|(c, _)| c.clone()).collect();
        if !green.is_empty() && !allow_green {
            out.refused.push((rel, green.into_iter().collect()));
            continue;
        }
        let entry = Entry { sha256: digest(&content), red: red.into_iter().collect(), green: green.into_iter().collect() };
        manifest.files.insert(rel.clone(), entry.clone());
        out.sealed.push((rel, entry));
    }
    if !out.sealed.is_empty() {
        manifest.save(manifest_path)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_ignores_whitespace_but_not_edits() {
        let a = digest("it('x', () => {\n  expect(1).toBe(1);\n});\n");
        assert_eq!(a.len(), 64);
        assert_eq!(a, digest("it('x', () => {\n\t\texpect(1).toBe(1);\n});"));
        assert_ne!(a, digest("it('x', () => {\n  expect(1).toBe(2);\n});\n"));
    }

    #[test]
    fn no_line_is_excluded_from_the_digest() {
        let base = "it('x', () => {});\n";
        // The old marker is just content now.
        assert_ne!(digest(base), digest("// exemplar:sealed abcd\nit('x', () => {});\n"));
        assert_ne!(digest(base), digest("it('x', () => {}); evil() // exemplar:sealed\n"));
    }

    #[test]
    fn check_compares_with_the_entry() {
        let e = Entry { sha256: digest("a b"), ..Default::default() };
        assert_eq!(check(Some(&e), "a  b\n"), SealState::Intact);
        assert_eq!(check(Some(&e), "a c"), SealState::Broken);
        assert_eq!(check(None, "a b"), SealState::Unsealed);
    }

    #[test]
    fn manifest_json_is_stable_and_round_trips() {
        let mut m = Manifest::default();
        m.files.insert("b.test.ts".into(), Entry { sha256: "bb".into(), red: vec!["X-A-001@abcd".into()], green: vec![] });
        m.files.insert("a.test.ts".into(), Entry { sha256: "aa".into(), red: vec![], green: vec!["X-A-002@abcd".into()] });
        let json = m.to_json();
        assert!(json.ends_with("}\n"));
        assert!(json.find("a.test.ts").unwrap() < json.find("b.test.ts").unwrap());
        assert_eq!(json.matches("\"green\"").count(), 1);
        assert_eq!(serde_json::from_str::<Manifest>(&json).unwrap(), m);
    }

    #[test]
    fn proven_checks_red_and_green() {
        let e = Entry { sha256: String::new(), red: vec!["A-B-001@1111".into()], green: vec!["A-B-002@2222".into()] };
        assert!(e.proven("A-B-001@1111") && e.proven("A-B-002@2222"));
        assert!(!e.proven("A-B-001@3333"));
    }
}
