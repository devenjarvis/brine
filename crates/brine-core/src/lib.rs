//! Brine: strict behavior specs (rules + examples) that compile to tests.
//!
//! The core is a library so every front end (the CLI, SDK generators, editor
//! tooling) reads specs the same way.

pub mod checklist;
pub mod config;
pub mod fmt;
pub mod gate;
pub mod gen_go;
pub mod gen_rust;
pub mod gen_ts;
pub mod hash;
pub mod lint;
pub mod model;
pub mod parse;
pub mod resolve;
pub mod results;
pub mod scaffold;
pub mod seal;
pub mod tree;
pub mod values;

use config::Config;
use model::Spec;
use parse::ParseError;

/// Every spec the config points at, parsed. Paths are root-relative.
pub fn load_specs(cfg: &Config) -> Result<Vec<Spec>, Vec<ParseError>> {
    let mut specs = vec![];
    let mut errors = vec![];
    for path in cfg.find(&cfg.specs) {
        let rel = cfg.rel(&path);
        match std::fs::read_to_string(&path) {
            Ok(src) => match parse::parse(&rel, &src) {
                Ok(s) => specs.push(s),
                Err(e) => errors.push(e),
            },
            Err(e) => errors.push(ParseError { path: rel, line: 0, message: e.to_string() }),
        }
    }
    if errors.is_empty() {
        Ok(specs)
    } else {
        Err(errors)
    }
}
