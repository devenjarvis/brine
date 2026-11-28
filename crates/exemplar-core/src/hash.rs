//! An example's version hash.

use crate::model::{Example, Rule};
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// An example's version: 4 hex characters over its rule's text (the statement,
/// then its `Always:` and `Not:` lines, in order) and its own text.
///
/// Whitespace and the example's ID are left out, so reformatting or assigning
/// an ID never makes tests stale; any change to the words does, including a
/// change to the rule it belongs to.
pub fn example_hash(rule: &Rule, example: &Example) -> String {
    example_full_hash(rule, example)[..4].to_string()
}

/// The full SHA-256 (hex) of the same canonical text `example_hash` hashes.
/// Tests pin the short form; `exemplar seal` records this one, so a spec edit
/// that happens to keep the 16-bit pin (easy to find by rewording) still shows.
pub fn example_full_hash(rule: &Rule, example: &Example) -> String {
    hex(&Sha256::digest(canonical(rule, example).as_bytes()))
}

/// The text an example's hash covers: its rule's statement, `Always:` and `Not:`
/// lines, then the example's kind, layers, title, steps and table.
fn canonical(rule: &Rule, example: &Example) -> String {
    let mut s = String::new();
    s.push_str(&format!("rule {}: {}\n", rule.id, norm(&rule.text)));
    for a in &rule.always {
        s.push_str(&format!("always: {}\n", norm(&a.text)));
    }
    for n in &rule.nots {
        s.push_str(&format!("not: {}\n", norm(&n.text)));
    }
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
    s
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ExampleKind, Statement};

    fn rule(always: &[&str], nots: &[&str]) -> Rule {
        let st = |t: &&str| Statement { text: t.to_string(), line: 0 };
        Rule {
            id: "R1".into(),
            text: "A booking reserves cookies".into(),
            always: always.iter().map(st).collect(),
            nots: nots.iter().map(st).collect(),
            examples: vec![],
            line: 0,
        }
    }

    fn hash_of(r: &Rule) -> String {
        let ex = Example {
            id: Some("T-001".into()),
            kind: ExampleKind::Single,
            layers: vec!["api".into()],
            title: "E".into(),
            steps: vec![],
            table: None,
            line: 0,
            tag_line: None,
        };
        example_hash(r, &ex)
    }

    #[test]
    fn always_and_not_lines_change_the_hash() {
        let base = hash_of(&rule(&["a"], &["x"]));
        assert_ne!(base, hash_of(&rule(&["a"], &["y"])));
        assert_ne!(base, hash_of(&rule(&["b"], &["x"])));
        assert_ne!(base, hash_of(&rule(&[], &["x"])));
        assert_ne!(hash_of(&rule(&["x"], &[])), hash_of(&rule(&[], &["x"])));
        assert_eq!(base, hash_of(&rule(&["a"], &["  x "])));
    }

    #[test]
    fn the_short_hash_is_a_prefix_of_the_full_one() {
        let r = rule(&["a"], &[]);
        let ex = Example {
            id: None,
            kind: ExampleKind::Single,
            layers: vec!["api".into()],
            title: "E".into(),
            steps: vec![],
            table: None,
            line: 0,
            tag_line: None,
        };
        let full = example_full_hash(&r, &ex);
        assert_eq!(full.len(), 64);
        assert!(full.starts_with(&example_hash(&r, &ex)));
    }
}
