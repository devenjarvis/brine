//! `exemplar checklist`: the tester's grounding. The rules come first, as a
//! checklist, then each example with its ID, hash, layers and steps.

use crate::model::Spec;
use crate::resolve::Resolved;

/// `filter`: an ID or ID prefix (`PICK`, `PICK-CUTOFF`, `PICK-INV-002`); empty for all.
pub fn checklist(spec: &Spec, resolved: &[Resolved], filter: &str) -> String {
    let f = &spec.feature;
    let picked: Vec<&Resolved> = resolved.iter().filter(|r| filter.is_empty() || r.id.starts_with(filter)).collect();
    let mut out = format!("# {} ({}): tester checklist\n\nSource: `{}`\n\n", f.title, f.prefix, spec.path);
    if !f.terms.is_empty() {
        out.push_str("## Terms\n\n");
        for t in &f.terms {
            out.push_str(&format!("- **{}**: {}\n", t.name, t.definition));
        }
        out.push('\n');
    }
    out.push_str("## Rules\n\nEvery test checks one example. Read the rule before its examples; `Not:` lines are\nrequirements too: never assert behavior they exclude.\n\n");
    for rule in &f.rules {
        let mine: Vec<&&Resolved> = picked.iter().filter(|r| r.rule_id == rule.id).collect();
        if mine.is_empty() {
            continue;
        }
        out.push_str(&format!("- [ ] **{}**: {}\n", rule.id, rule.text));
        for a in &rule.always {
            out.push_str(&format!("  - Always: {}\n", a.text));
        }
        for n in &rule.nots {
            out.push_str(&format!("  - Not: {}\n", n.text));
        }
    }
    out.push_str("\n## Examples\n");
    for r in picked {
        out.push_str(&format!("\n### {}@{} [{}]: {}\n\nRule {}. ", r.id, r.hash, r.layers.join(", "), r.title, r.rule_id));
        match &r.rows {
            None => out.push_str("One test per layer.\n\n"),
            Some(rows) => out.push_str(&format!(
                "One test per row per layer ({}).\n\n",
                rows.iter().map(|x| format!("{}{}", r.id, x.id)).collect::<Vec<_>>().join(", ")
            )),
        }
        for s in &r.steps {
            out.push_str(&format!("    {} {}\n", s.keyword, s.text));
        }
        if let Some(rows) = &r.rows {
            out.push('\n');
            for row in rows {
                let vals: Vec<String> = row.values.iter().map(|(k, v)| format!("{k}={}", v.to_json())).collect();
                out.push_str(&format!("    row {}: {}\n", row.id, vals.join(", ")));
            }
        }
    }
    out
}
