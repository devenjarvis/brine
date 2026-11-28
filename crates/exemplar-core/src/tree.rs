//! The tree fingerprint: what the project's files were when `exemplar run` started,
//! so the gate can tell when the results no longer describe the tree.
//!
//! Which files count:
//!
//! - `[results] tree` globs, when given: every matching file under the root.
//! - Otherwise, in a git work tree: the files git knows under the root, tracked
//!   (as in the index) plus untracked files it does not ignore. Unmodified files
//!   cost nothing to fingerprint: their id is the index's blob ID. Modified and
//!   untracked ones are hashed with `git hash-object`, so a file's id is the same
//!   whether it is committed, staged or only on disk.
//! - Otherwise (no git, or git knows no file under the root): every file under
//!   the root, skipping hidden directories, `target` and `node_modules`.
//!
//! Never counted: the seal manifest (`exemplar.seals.json`, written by `seal`
//! after a red run), the results directory, and `[results] junit` files.
//!
//! The fingerprint is a SHA-256 over every `(path, id)`. Each run also keeps its
//! file list (`runs/<id>/tree.json`) so the gate can name what changed.

use crate::config::Config;
use crate::seal;
use globset::{Glob, GlobSetBuilder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// The run's file list, in its run directory.
pub const TREE_FILE: &str = "tree.json";

/// What `latest.json` records about the tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fingerprint {
    /// `git`, `globs` or `files`: which files were counted (see the module docs).
    pub source: String,
    /// SHA-256 (hex) over every file's path and id.
    pub sha256: String,
    /// How many files it covers.
    pub files: usize,
}

/// The files counted, root-relative path -> content id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tree {
    pub source: String,
    pub files: BTreeMap<String, String>,
}

impl Tree {
    pub fn fingerprint(&self) -> Fingerprint {
        let mut h = Sha256::new();
        h.update(self.source.as_bytes());
        h.update(b"\n");
        for (path, id) in &self.files {
            h.update(id.as_bytes());
            h.update(b" ");
            h.update(path.as_bytes());
            h.update(b"\0");
        }
        let sha256 = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        Fingerprint { source: self.source.clone(), sha256, files: self.files.len() }
    }

    /// Paths added, removed or changed between `self` (before) and `now`, sorted.
    pub fn changed(&self, now: &Tree) -> Vec<String> {
        let mut out: Vec<String> = now.files.iter().filter(|(p, id)| self.files.get(*p) != Some(id)).map(|(p, _)| p.clone()).collect();
        out.extend(self.files.keys().filter(|p| !now.files.contains_key(*p)).cloned());
        out.sort();
        out
    }
}

/// The project's files as they are now.
pub fn scan(cfg: &Config) -> Result<Tree, String> {
    let excluded = exclusions(cfg)?;
    let mut tree = if !cfg.results.tree.is_empty() {
        let files = cfg.find(&cfg.results.tree).into_iter().map(|p| (cfg.rel(&p), p)).filter(|(r, _)| !excluded(r));
        Tree { source: "globs".into(), files: hash_files(files)? }
    } else {
        match git_tree(&cfg.root)? {
            Some(t) if !t.files.is_empty() => t,
            _ => Tree { source: "files".into(), files: hash_files(walk(cfg).into_iter())? },
        }
    };
    tree.files.retain(|p, _| !excluded(p));
    Ok(tree)
}

/// Paths the fingerprint never counts.
fn exclusions(cfg: &Config) -> Result<impl Fn(&str) -> bool, String> {
    let results = cfg.results.dir.trim_start_matches("./").trim_end_matches('/').to_string();
    let mut b = GlobSetBuilder::new();
    for p in &cfg.results.junit {
        b.add(Glob::new(p).map_err(|e| e.to_string())?);
    }
    let junit = b.build().map_err(|e| e.to_string())?;
    Ok(move |p: &str| {
        p == seal::MANIFEST_NAME || (!results.is_empty() && (p == results || p.starts_with(&format!("{results}/")))) || junit.is_match(p)
    })
}

fn walk(cfg: &Config) -> Vec<(String, std::path::PathBuf)> {
    walkdir::WalkDir::new(&cfg.root)
        .into_iter()
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            !(e.depth() > 0 && e.file_type().is_dir() && (n.starts_with('.') || n == "node_modules" || n == "target"))
        })
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| (cfg.rel(e.path()), e.into_path()))
        .collect()
}

fn hash_files(files: impl Iterator<Item = (String, std::path::PathBuf)>) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for (rel, path) in files {
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        out.insert(rel, Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect());
    }
    Ok(out)
}

fn git(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("git").arg("-C").arg(root).args(args).stderr(Stdio::null()).output().ok()?;
    out.status.success().then_some(out.stdout)
}

fn nul_split(bytes: &[u8]) -> impl Iterator<Item = String> + '_ {
    bytes.split(|b| *b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned())
}

/// The files git knows under `root`, or `None` when `root` is not in a git work tree.
fn git_tree(root: &Path) -> Result<Option<Tree>, String> {
    // Paths from ls-files are relative to `-C root`, so only files under the root are listed.
    let Some(index) = git(root, &["ls-files", "-s", "-z"]) else { return Ok(None) };
    let mut files = BTreeMap::new();
    for entry in nul_split(&index) {
        // `<mode> <blob> <stage>\t<path>`
        let Some((meta, path)) = entry.split_once('\t') else { continue };
        let blob = meta.split(' ').nth(1).unwrap_or_default();
        files.insert(path.to_string(), blob.to_string());
    }
    // Modified (and deleted) tracked files, and untracked files git does not ignore.
    let dirty = git(root, &["ls-files", "-z", "-m", "-o", "--exclude-standard"]).ok_or("git ls-files failed")?;
    let mut to_hash = vec![];
    for path in nul_split(&dirty) {
        let full = root.join(&path);
        if full.is_file() {
            if !path.contains('\n') {
                to_hash.push(path);
            }
        } else if !full.exists() {
            files.remove(&path);
        }
    }
    to_hash.sort();
    to_hash.dedup();
    if !to_hash.is_empty() {
        let mut child = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["hash-object", "--stdin-paths"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("git hash-object: {e}"))?;
        let input = to_hash.join("\n") + "\n";
        let mut stdin = child.stdin.take().ok_or("git hash-object: no stdin")?;
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let out = child.wait_with_output().map_err(|e| format!("git hash-object: {e}"))?;
        let _ = writer.join();
        if !out.status.success() {
            return Err(format!("git hash-object failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        let ids: Vec<String> = String::from_utf8_lossy(&out.stdout).lines().map(String::from).collect();
        if ids.len() != to_hash.len() {
            return Err(format!("git hash-object returned {} ids for {} files", ids.len(), to_hash.len()));
        }
        files.extend(to_hash.into_iter().zip(ids));
    }
    Ok(Some(Tree { source: "git".into(), files }))
}

/// Save the run's file list in its run directory.
pub fn save(run_dir: &Path, tree: &Tree) -> Result<(), String> {
    let path = run_dir.join(TREE_FILE);
    std::fs::write(&path, serde_json::to_string(tree).unwrap() + "\n").map_err(|e| format!("{}: {e}", path.display()))
}

/// A run's file list, if it kept one.
pub fn load(run_dir: &Path) -> Option<Tree> {
    serde_json::from_str(&std::fs::read_to_string(run_dir.join(TREE_FILE)).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &str)]) -> Tree {
        Tree { source: "files".into(), files: files.iter().map(|(p, i)| (p.to_string(), i.to_string())).collect() }
    }

    #[test]
    fn fingerprint_covers_paths_and_ids() {
        let a = tree(&[("a", "1"), ("b", "2")]);
        assert_eq!(a.fingerprint(), tree(&[("b", "2"), ("a", "1")]).fingerprint());
        assert_eq!(a.fingerprint().files, 2);
        assert_ne!(a.fingerprint().sha256, tree(&[("a", "1"), ("b", "3")]).fingerprint().sha256);
        assert_ne!(a.fingerprint().sha256, tree(&[("a", "1"), ("c", "2")]).fingerprint().sha256);
        let mut g = a.clone();
        g.source = "git".into();
        assert_ne!(a.fingerprint().sha256, g.fingerprint().sha256);
    }

    #[test]
    fn changed_names_added_removed_and_edited_files() {
        let before = tree(&[("a", "1"), ("b", "2"), ("c", "3")]);
        let now = tree(&[("a", "1"), ("b", "9"), ("d", "4")]);
        assert_eq!(before.changed(&now), vec!["b", "c", "d"]);
        assert!(before.changed(&before).is_empty());
    }
}
