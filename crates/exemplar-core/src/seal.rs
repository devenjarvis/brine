//! The seal manifest, `exemplar.seals.json` at the project root.
//!
//! `exemplar seal` records, for each finished test file, the SHA-256 of its
//! exact bytes, with only line endings normalised (CRLF -> LF, so a checkout on
//! Windows still matches). Any other edit, whitespace inside a string literal
//! or a line break that changes how TS inserts semicolons, changes it. The gate
//! compares the files on disk with the manifest and reports a difference as
//! `modified`. No line of a test file is ever excluded from the digest.
//!
//! The manifest lives outside the test files so a team can guard that one file
//! (CODEOWNERS, branch protection) and CI can supply it from a trusted ref.
//!
//! The manifest also carries the red run: at seal time every case in the file
//! must have been failing (the tester proved the test fails without the
//! implementation). Those cases are listed as `red` (`<case>@<hash>`); cases
//! sealed on purpose while passing are listed as `green` (`--allow-green`).
//!
//! And it records what the tests were sealed against: `examples` maps each
//! example the file tests to the full SHA-256 of its text (see
//! `hash::example_full_hash`). Tests pin only 4 hex characters, which a reworded
//! spec can match by brute force; the gate compares the full hash and reports a
//! difference as `stale`.
//!
//! ```json
//! {
//!   "version": 2,
//!   "files": {
//!     "src/cart.test.ts": {
//!       "sha256": "...",
//!       "examples": { "SHOP-TOTAL-001": "...", "SHOP-TOTAL-002": "..." },
//!       "red": ["SHOP-TOTAL-001@ab12"],
//!       "green": ["SHOP-TOTAL-002@cd34"]
//!     }
//!   }
//! }
//! ```
//!
//! (`green` is omitted when empty; keys are sorted.) Version 1 manifests (no
//! `examples`, a whitespace-blind digest) are refused by the gate; `exemplar
//! seal` upgrades the file, and every version 1 entry it did not re-seal then
//! shows as `modified` until it is.

use crate::config::Config;
use crate::resolve::Resolved;
use crate::results::{self, Outcome};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const MANIFEST_NAME: &str = "exemplar.seals.json";

/// The manifest format this version reads and writes.
pub const VERSION: u32 = 2;

/// Full SHA-256 (hex) of the content's exact bytes, CRLF normalised to LF.
pub fn digest(content: &str) -> String {
    let body = content.replace("\r\n", "\n");
    Sha256::digest(body.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub sha256: String,
    /// Example ID -> full SHA-256 of its text when the file was sealed.
    #[serde(default)]
    pub examples: BTreeMap<String, String>,
    /// `<case>@<hash>` of cases that were failing when the file was sealed.
    #[serde(default)]
    pub red: Vec<String>,
    /// `<case>@<hash>` of cases sealed while passing, on purpose (`--allow-green`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub green: Vec<String>,
}

impl Entry {
    pub fn proven(&self, case_at_hash: &str) -> bool {
        self.cases().any(|c| c == case_at_hash)
    }

    /// Every `<case>@<hash>` this entry vouches for.
    pub fn cases(&self) -> impl Iterator<Item = &String> {
        self.red.iter().chain(&self.green)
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
        Manifest { version: VERSION, files: BTreeMap::new() }
    }
}

impl Manifest {
    /// An absent file is an empty manifest; an unreadable or malformed one, or one
    /// in another format version, is an error.
    pub fn load(path: &Path) -> Result<Manifest, String> {
        let m = Self::load_any(path)?;
        if m.version != VERSION {
            return Err(format!(
                "{}: seal manifest format version {}, this exemplar reads version {VERSION} \
                 (exact-byte digests and full example hashes). Re-seal every file: run the tests red \
                 (`exemplar run -- <command>`), then `exemplar seal <files>`",
                path.display(),
                m.version
            ));
        }
        Ok(m)
    }

    /// Like `load`, but takes a version 1 manifest too (upgraded to the current
    /// version on save), so `exemplar seal` can re-seal it.
    fn load_for_seal(path: &Path) -> Result<Manifest, String> {
        let mut m = Self::load_any(path)?;
        match m.version {
            1 => m.version = VERSION,
            VERSION => {}
            v => return Err(format!("{}: seal manifest format version {v} is newer than this exemplar ({VERSION})", path.display())),
        }
        Ok(m)
    }

    fn load_any(path: &Path) -> Result<Manifest, String> {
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
/// refused (and left out of the manifest) unless `allow_green`. `examples` are
/// the specs' current examples: a case in the results that is not one of them at
/// the hash it pins is an error (a stale or orphaned test cannot be sealed), and
/// then nothing is written.
pub fn seal_files(cfg: &Config, examples: &[Resolved], files: &[PathBuf], manifest_path: &Path, allow_green: bool) -> Result<SealOutcome, String> {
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
    // case -> its example
    let by_case: BTreeMap<String, &Resolved> = examples.iter().flat_map(|e| e.cases().into_iter().map(move |c| (c, e))).collect();
    let mut manifest = Manifest::load_for_seal(manifest_path)?;
    let mut out = SealOutcome { warnings: loaded.warnings, ..Default::default() };
    for f in files {
        let p = if f.is_absolute() { f.clone() } else { cfg.root.join(f) };
        let content = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let rel = cfg.rel(&p);
        // case@hash -> whether any result for it was red
        let mut cases: BTreeMap<String, bool> = BTreeMap::new();
        // example ID -> full hash of the text the tests were written against
        let mut texts: BTreeMap<String, String> = BTreeMap::new();
        for t in tests.iter().filter(|t| t.file == rel) {
            match by_case.get(&t.case) {
                None => {
                    return Err(format!(
                        "{rel}: {}@{} is not in any spec (removed or renamed?): remove the test, run the tests again, then seal",
                        t.case, t.pin
                    ))
                }
                Some(ex) if ex.hash != t.pin => {
                    return Err(format!(
                        "{rel}: {} is pinned @{}, the spec is @{}: review the test against the spec, re-pin it, run it red, then seal",
                        t.case, t.pin, ex.hash
                    ))
                }
                Some(ex) => {
                    texts.insert(ex.id.clone(), ex.full_hash.clone());
                }
            }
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
        let entry = Entry { sha256: digest(&content), examples: texts, red: red.into_iter().collect(), green: green.into_iter().collect() };
        out.sealed.push((rel, entry));
    }
    // Only once every file checked out is anything written.
    for (rel, entry) in &out.sealed {
        manifest.files.insert(rel.clone(), entry.clone());
    }
    if !out.sealed.is_empty() {
        manifest.save(manifest_path)?;
    }
    Ok(out)
}

/// Drop `files` from the manifest (`exemplar seal --remove`): the tester's way to
/// retire a sealed test file, for instance after its example left the spec. The
/// files need not exist. Returns the root-relative paths removed; naming a file
/// the manifest does not hold is an error, and then nothing is written.
pub fn remove_files(cfg: &Config, files: &[PathBuf], manifest_path: &Path) -> Result<Vec<String>, String> {
    let mut manifest = Manifest::load_for_seal(manifest_path)?;
    let mut removed = vec![];
    for f in files {
        let p = if f.is_absolute() { f.clone() } else { cfg.root.join(f) };
        let rel = cfg.rel(&p);
        if manifest.files.remove(&rel).is_none() {
            return Err(format!("{rel} is not in {}", manifest_path.display()));
        }
        removed.push(rel);
    }
    manifest.save(manifest_path)?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_covers_every_byte_but_line_endings() {
        let a = digest("it('x', () => {\n  expect(1).toBe(1);\n});\n");
        assert_eq!(a.len(), 64);
        assert_eq!(a, digest("it('x', () => {\r\n  expect(1).toBe(1);\r\n});\r\n"));
        assert_ne!(a, digest("it('x', () => {\n  expect(1).toBe(2);\n});\n"));
        // Whitespace is content: in string literals, and in TS where a line break inserts a semicolon.
        assert_ne!(digest(r#"line.split_once(": ")"#), digest(r#"line.split_once(":")"#));
        assert_ne!(digest(r#"err("not found")"#), digest(r#"err("notfound")"#));
        assert_ne!(digest("return x;\n"), digest("return\nx;\n"));
        assert_ne!(a, digest("it('x', () => {\n\texpect(1).toBe(1);\n});\n"));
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
        let e = Entry { sha256: digest("a b\n"), ..Default::default() };
        assert_eq!(check(Some(&e), "a b\r\n"), SealState::Intact);
        assert_eq!(check(Some(&e), "a  b\n"), SealState::Broken);
        assert_eq!(check(Some(&e), "a c"), SealState::Broken);
        assert_eq!(check(None, "a b"), SealState::Unsealed);
    }

    #[test]
    fn manifest_json_is_stable_and_round_trips() {
        let mut m = Manifest::default();
        let examples = [("X-A-001".to_string(), "ff".to_string())].into();
        m.files.insert("b.test.ts".into(), Entry { sha256: "bb".into(), examples, red: vec!["X-A-001@abcd".into()], green: vec![] });
        m.files.insert("a.test.ts".into(), Entry { sha256: "aa".into(), green: vec!["X-A-002@abcd".into()], ..Default::default() });
        let json = m.to_json();
        assert!(json.ends_with("}\n"));
        assert!(json.find("a.test.ts").unwrap() < json.find("b.test.ts").unwrap());
        assert_eq!(json.matches("\"green\"").count(), 1);
        assert!(json.contains("\"version\": 2"));
        assert_eq!(serde_json::from_str::<Manifest>(&json).unwrap(), m);
    }

    #[test]
    fn a_version_1_manifest_is_refused_by_load_but_upgraded_by_seal() {
        let dir = std::env::temp_dir().join(format!("exemplar-seal-v1-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(MANIFEST_NAME);
        std::fs::write(&path, r#"{"version": 1, "files": {"a.rs": {"sha256": "aa", "red": ["X-A-001@abcd"]}}}"#).unwrap();
        let err = Manifest::load(&path).unwrap_err();
        assert!(err.contains("version 1") && err.contains("exemplar seal"), "{err}");
        let m = Manifest::load_for_seal(&path).unwrap();
        assert_eq!(m.version, VERSION);
        assert!(m.files["a.rs"].examples.is_empty());
        std::fs::write(&path, r#"{"version": 3, "files": {}}"#).unwrap();
        assert!(Manifest::load(&path).is_err() && Manifest::load_for_seal(&path).is_err());
    }

    #[test]
    fn proven_checks_red_and_green() {
        let e = Entry { red: vec!["A-B-001@1111".into()], green: vec!["A-B-002@2222".into()], ..Default::default() };
        assert!(e.proven("A-B-001@1111") && e.proven("A-B-002@2222"));
        assert!(!e.proven("A-B-001@3333"));
    }
}
