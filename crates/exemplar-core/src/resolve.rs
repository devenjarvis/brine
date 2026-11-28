//! Resolved examples: IDs, hashes, typed values, and table rows expanded into
//! concrete steps. Everything the generator, checklist and gate share.

use crate::hash::{example_full_hash, example_hash};
use crate::model::*;
use crate::values::{self, Value};
use regex::Regex;
use serde::Serialize;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedStep {
    pub keyword: &'static str,
    pub text: String,
    pub values: Vec<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedRow {
    pub id: String,
    pub values: Vec<(String, Value)>,
    pub steps: Vec<ResolvedStep>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resolved {
    pub id: String,
    pub hash: String,
    /// The full SHA-256 behind `hash`, recorded by `exemplar seal` and checked by the gate.
    #[serde(skip)]
    pub full_hash: String,
    pub feature: String,
    pub spec_path: String,
    pub rule_id: String,
    pub rule_text: String,
    pub title: String,
    pub layers: Vec<String>,
    pub steps: Vec<ResolvedStep>,
    pub rows: Option<Vec<ResolvedRow>>,
}

impl Resolved {
    /// Every case the gate expects a test for: the example, or each row of it.
    pub fn cases(&self) -> Vec<String> {
        match &self.rows {
            None => vec![self.id.clone()],
            Some(rows) => rows.iter().map(|r| format!("{}{}", self.id, r.id)).collect(),
        }
    }
}

fn placeholder_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"<([a-z][a-z0-9_]*)>").unwrap())
}

fn step(keyword: Keyword, text: String) -> ResolvedStep {
    ResolvedStep { keyword: keyword.as_str(), values: values::extract(&text), text }
}

/// Examples without an ID are skipped (lint reports them).
pub fn resolve(spec: &Spec) -> Vec<Resolved> {
    let f = &spec.feature;
    let mut out = vec![];
    for rule in &f.rules {
        for ex in &rule.examples {
            let Some(id) = &ex.id else { continue };
            let rows = ex.table.as_ref().map(|t| {
                t.rows
                    .iter()
                    .map(|r| {
                        let get = |name: &str| t.column(name).map(|c| r[c].clone()).unwrap_or_default();
                        let steps = ex
                            .steps
                            .iter()
                            .map(|s| {
                                let text = placeholder_re().replace_all(&s.text, |c: &regex::Captures| get(&c[1])).into_owned();
                                step(s.keyword, text)
                            })
                            .collect();
                        ResolvedRow {
                            id: r[0].clone(),
                            values: t.headers.iter().zip(r.iter()).skip(1).map(|(h, v)| (h.clone(), values::cell(v))).collect(),
                            steps,
                        }
                    })
                    .collect()
            });
            out.push(Resolved {
                id: id.clone(),
                hash: example_hash(rule, ex),
                full_hash: example_full_hash(rule, ex),
                feature: f.prefix.clone(),
                spec_path: spec.path.clone(),
                rule_id: rule.id.clone(),
                rule_text: rule.text.clone(),
                title: ex.title.clone(),
                layers: ex.layers.clone(),
                steps: ex.steps.iter().map(|s| step(s.keyword, s.text.clone())).collect(),
                rows,
            });
        }
    }
    out
}
