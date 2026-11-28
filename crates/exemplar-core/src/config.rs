//! `exemplar.toml`, read from the project root.
//!
//! ```toml
//! specs = ["specs/**/*.feature"]
//! require_seal = true
//! require_red = false   # true: a case with no failing run recorded at seal time is `unproven`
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

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Results {
    #[serde(default)]
    pub junit: Vec<String>,
    /// JUnit file (root-relative) -> the package directory its test paths are relative to,
    /// for runners started inside a sub-package: `base = { "reports/junit/worker.xml" = "workers/api" }`.
    #[serde(default)]
    pub base: std::collections::BTreeMap<String, String>,
}

fn default_specs() -> Vec<String> {
    vec!["specs/**/*.feature".into()]
}

impl Default for Config {
    fn default() -> Self {
        Config { specs: default_specs(), require_seal: false, require_red: false, layers: vec![], results: Results::default(), root: PathBuf::from(".") }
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
        check("results.junit", &self.results.junit)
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
