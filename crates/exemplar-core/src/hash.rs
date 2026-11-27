//! An example's version hash.

use crate::model::{Example, Rule};
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8], n: usize) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()[..n].to_string()
}

/// An example's version: 4 hex characters over its rule's text and its own text.
///
/// Whitespace and the example's ID are left out, so reformatting or assigning
/// an ID never makes tests stale; any change to the words does, including a
/// change to the rule it belongs to.
pub fn example_hash(rule: &Rule, example: &Example) -> String {
    let mut s = String::new();
    s.push_str(&format!("rule {}: {}\n", rule.id, norm(&rule.text)));
    s.push_str(&format!("{:?} [{}]: {}\n", example.kind, example.layers.join(","), norm(&example.title)));
    for step in &example.steps {
        s.push_str(&format!("{} {}\n", step.keyword.as_str(), norm(&step.text)));
    }
    if let Some(t) = &example.table {
        s.push_str(&t.headers.join("|"));
        s.push('\n');
        for r in &t.rows {
            s.push_str(&r.iter().map(|c| norm(c)).collect::<Vec<_>>().join("|"));
            s.push('\n');
        }
    }
    hex(&Sha256::digest(s.as_bytes()), 4)
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
