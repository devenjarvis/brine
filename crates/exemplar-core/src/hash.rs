//! An example's version hash.

use crate::model::{Example, Rule};
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8], n: usize) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()[..n].to_string()
}

/// An example's version: 4 hex characters over its rule's text (the statement,
/// then its `Always:` and `Not:` lines, in order) and its own text.
///
/// Whitespace and the example's ID are left out, so reformatting or assigning
/// an ID never makes tests stale; any change to the words does, including a
/// change to the rule it belongs to.
pub fn example_hash(rule: &Rule, example: &Example) -> String {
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
    hex(&Sha256::digest(s.as_bytes()), 4)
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
}
