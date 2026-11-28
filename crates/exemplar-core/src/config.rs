//! `exemplar.toml`, read from the project root.
//!
//! ```toml
//! specs = ["specs/**/*.feature"]
//! require_seal = true
//! require_red = false   # true: a case with no failing run recorded at seal time is `unproven`
//! require_assertions = false   # true: every outcome step must have asserted (SDK step facts)
//! require_values_read = false  # true: every outcome step must have read all its typed values
//! require_typed_outcomes = false  # true: an outcome step with no typed value is a lint error
//!
//! # First match wins, so list narrower globs first.
//! [[layer]]
//! name = "ui"
//! tests = ["src/**/*.svelte.test.ts"]
//!
//! [[layer]]
//! name = "api"
//! tests = ["workers/api/src/**/*.test.ts"]
//!
//! [results]
//! dir = ".exemplar/results"   # SDK results; `exemplar run` makes runs/<id> here
//! require_run = false         # true: only results from the latest `exemplar run` count
//! require_clean_exit = true   # the latest run's command must have exited 0
//! require_current_tree = true # the tree must be as it was when the latest run started
//! tree = []                   # globs the tree fingerprint covers; empty: git's files (or every file)
//! junit = ["reports/junit/*.xml"]
//! base = { "reports/junit/worker.xml" = "workers/api" }
//! ```

use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default = "default_specs")]
    pub specs: Vec<String>,
    #[serde(default)]
    pub require_seal: bool,
    /// A passing case needs a failing run recorded at seal time (else `unproven`).
    #[serde(default)]
    pub require_red: bool,
    /// Every outcome step of a passing case must have made an assertion (`unasserted` otherwise).
    #[serde(default)]
    pub require_assertions: bool,
    /// Every outcome step of a passing case must have read all its typed values (`unread` otherwise).
    #[serde(default)]
    pub require_values_read: bool,
    /// An outcome step with no typed value is a lint error (E014), not a warning (W002).
    #[serde(default)]
    pub require_typed_outcomes: bool,
    #[serde(default, rename = "layer")]
    pub layers: Vec<LayerConfig>,
    #[serde(default)]
    pub results: Results,
    /// Project root (the directory holding exemplar.toml). Not read from the file.
    #[serde(skip)]
    pub root: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerConfig {
    pub name: String,
    pub tests: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Results {
    /// Root-relative directory for SDK results (`.jsonl`). `exemplar run` puts each run in
    /// `runs/<id>` here and records the latest in `latest.json`.
    #[serde(default = "default_results_dir")]
    pub dir: String,
    /// Only results from the latest `exemplar run` count.
    #[serde(default)]
    pub require_run: bool,
    /// The gate fails when the latest run's command did not exit 0 (or a signal ended it).
    #[serde(default = "yes")]
    pub require_clean_exit: bool,
    /// The gate fails when the tree's fingerprint differs from the one the latest run recorded.
    #[serde(default = "yes")]
    pub require_current_tree: bool,
    /// Globs (root-relative) of the files the tree fingerprint covers. Empty: the files git
    /// knows (tracked, plus untracked files it does not ignore), or every file outside a git repo.
    #[serde(default)]
    pub tree: Vec<String>,
    /// JUnit XML globs: the fallback for tests that do not use an exemplar SDK.
    #[serde(default)]
    pub junit: Vec<String>,
    /// JUnit file (root-relative) -> the package directory its test paths are relative to,
    /// for runners started inside a sub-package: `base = { "reports/junit/worker.xml" = "workers/api" }`.
    #[serde(default)]
    pub base: std::collections::BTreeMap<String, String>,
}

pub const DEFAULT_RESULTS_DIR: &str = ".exemplar/results";

fn yes() -> bool {
    true
}

fn default_results_dir() -> String {
    DEFAULT_RESULTS_DIR.into()
}

impl Default for Results {
    fn default() -> Self {
        Results {
            dir: default_results_dir(),
            require_run: false,
            require_clean_exit: true,
            require_current_tree: true,
            tree: vec![],
            junit: vec![],
            base: Default::default(),
        }
    }
}

fn default_specs() -> Vec<String> {
    vec!["specs/**/*.feature".into()]
}

impl Default for Config {
    fn default() -> Self {
        Config {
            specs: default_specs(),
            require_seal: false,
            require_red: false,
            require_assertions: false,
            require_values_read: false,
            require_typed_outcomes: false,
            layers: vec![],
            results: Results::default(),
            root: PathBuf::from("."),
        }
    }
}

impl Config {
    pub fn load(root: &Path) -> Result<Config, String> {
        let path = root.join("exemplar.toml");
        let mut cfg = if path.exists() {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            toml::from_str::<Config>(&text).map_err(|e| format!("{}: {e}", path.display()))?
        } else {
            Config::default()
        };
        cfg.root = root.to_path_buf();
        cfg.validate_globs().map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(cfg)
    }

    /// Every glob in the config must compile; the error names the bad pattern.
    fn validate_globs(&self) -> Result<(), String> {
        let check = |key: &str, pats: &[String]| -> Result<(), String> {
            for p in pats {
                Glob::new(p).map_err(|e| format!("invalid glob `{p}` in {key}: {e}"))?;
            }
            Ok(())
        };
        check("specs", &self.specs)?;
        for l in &self.layers {
            check(&format!("[[layer]] `{}` tests", l.name), &l.tests)?;
        }
        check("results.junit", &self.results.junit)?;
        check("results.tree", &self.results.tree)
    }

    pub fn lint_options(&self) -> crate::lint::Options {
        crate::lint::Options { require_typed_outcomes: self.require_typed_outcomes }
    }

    pub fn layer_names(&self) -> Vec<String> {
        self.layers.iter().map(|l| l.name.clone()).collect()
    }

    /// The layer a test file belongs to (path relative to the root, `/` separators).
    pub fn layer_of(&self, rel_path: &str) -> Option<String> {
        let rel = rel_path.trim_start_matches("./");
        for layer in &self.layers {
            if globset(&layer.tests).is_ok_and(|g| g.is_match(rel)) {
                return Some(layer.name.clone());
            }
        }
        None
    }

    /// Files under the root matching any of `patterns`.
    pub fn find(&self, patterns: &[String]) -> Vec<PathBuf> {
        let Ok(set) = globset(patterns) else { return vec![] };
        let mut out: Vec<PathBuf> = walkdir::WalkDir::new(&self.root)
            .into_iter()
            .filter_entry(|e| {
                let n = e.file_name().to_string_lossy();
                !(e.depth() > 0 && (n == "node_modules" || n == ".git" || n == "target"))
            })
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .filter(|e| set.is_match(self.rel(e.path())))
            .map(|e| e.into_path())
            .collect();
        out.sort();
        out
    }

    /// `path` relative to the root, with `/` separators.
    pub fn rel(&self, path: &Path) -> String {
        let p = path.strip_prefix(&self.root).unwrap_or(path);
        p.to_string_lossy().replace('\\', "/").trim_start_matches("./").to_string()
    }
}

fn globset(patterns: &[String]) -> Result<GlobSet, globset::Error> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        b.add(Glob::new(p)?);
    }
    b.build()
}
