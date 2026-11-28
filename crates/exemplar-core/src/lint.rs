//! `exemplar lint`: a spec is strict, so these are errors unless marked warnings.

use crate::model::*;
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub code: &'static str,
    pub severity: Severity,
    pub path: String,
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(f, "{}:{}: {sev} {}: {}", self.path, self.line, self.code, self.message)
    }
}

/// Words that make a statement a wish instead of a spec. Quoted text is ignored.
const HEDGES: &[&str] = &[
    "should", "may", "might", "could", "ideally", "probably", "usually", "tbd", "todo", "correctly", "properly",
    "appropriately", "successfully", "as expected", "works",
];

fn placeholder_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"<([a-z][a-z0-9_]*)>").unwrap())
}

fn unquoted(text: &str) -> String {
    let mut out = String::new();
    let mut in_q = false;
    for ch in text.chars() {
        if ch == '"' {
            in_q = !in_q;
        } else if !in_q {
            out.push(ch);
        }
    }
    out
}

/// Hedge matching is case-insensitive except for the month: a capitalised `May`
/// is the month, not the hedge, when it sits next to a day number (`May 5`,
/// `5 May`) or follows `in` / `on` (`in May`). A lowercase `may`, and a
/// sentence-initial `May the ...`, are still hedges.
fn is_month_may(words: &[&str], i: usize) -> bool {
    if words[i] != "May" {
        return false;
    }
    let is_day = |w: &&str| !w.is_empty() && w.len() <= 2 && w.chars().all(|c| c.is_ascii_digit());
    let prev = i.checked_sub(1).map(|j| words[j]);
    words.get(i + 1).is_some_and(is_day)
        || prev.as_ref().is_some_and(is_day)
        || matches!(prev, Some("in" | "on"))
}

fn hedge_in(text: &str) -> Option<&'static str> {
    let raw = unquoted(text);
    let t = raw.to_lowercase();
    let words: Vec<&str> = raw.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    HEDGES.iter().copied().find(|h| {
        if h.contains(' ') {
            t.contains(h)
        } else {
            words.iter().enumerate().any(|(i, w)| w.to_lowercase() == *h && !(*h == "may" && is_month_may(&words, i)))
        }
    })
}

/// Lint settings taken from `exemplar.toml`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// An outcome step with no typed value is an error (E014) instead of a warning (W002).
    pub require_typed_outcomes: bool,
}

/// Quote the last word of `text`, as a hint: `the booking is pending` -> `the booking is "pending"`.
fn quote_hint(text: &str) -> String {
    let t = text.trim_end_matches(|c: char| !c.is_alphanumeric());
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '\'' || c == '-';
    let at = t.char_indices().rev().find(|(_, c)| !word(*c)).map_or(0, |(i, c)| i + c.len_utf8());
    format!("{}\"{}\"", &t[..at], &t[at..])
}

/// The cases of an outcome step that hold no typed value, as (row ID, text):
/// the step itself (no row ID) in a plain example, or each table row whose text
/// has none after placeholder substitution (as `resolve` substitutes).
fn untyped(step: &Step, ex: &Example) -> Vec<(Option<String>, String)> {
    let placeholders = || placeholder_re().captures_iter(&step.text).map(|c| c[1].to_string());
    match &ex.table {
        Some(t) if ex.kind == ExampleKind::Table => {
            // A placeholder with no column is E005; there is nothing to substitute.
            if placeholders().any(|p| t.column(&p).is_none()) {
                return vec![];
            }
            t.rows
                .iter()
                .map(|r| {
                    let text = placeholder_re().replace_all(&step.text, |c: &regex::Captures| {
                        t.column(&c[1]).and_then(|i| r.get(i)).cloned().unwrap_or_default()
                    });
                    (r.first().cloned(), text.into_owned())
                })
                .filter(|(_, text)| crate::values::extract(text).is_empty())
                .collect()
        }
        // A placeholder outside an outline is E005; its text is not what runs.
        _ if placeholders().next().is_some() => vec![],
        _ if crate::values::extract(&step.text).is_empty() => vec![(None, step.text.clone())],
        _ => vec![],
    }
}

pub fn lint(specs: &[Spec], known_layers: &[String]) -> Vec<Finding> {
    lint_with(specs, known_layers, Options::default())
}

pub fn lint_with(specs: &[Spec], known_layers: &[String], opts: Options) -> Vec<Finding> {
    let mut out = vec![];
    let mut seen_ids: HashMap<String, (String, usize)> = HashMap::new();
    let mut seen_prefixes: HashMap<String, String> = HashMap::new();

    for spec in specs {
        let path = spec.path.clone();
        let f = &spec.feature;
        let mut push = |code, severity, line, message: String| {
            out.push(Finding { code, severity, path: path.clone(), line, message })
        };

        match seen_prefixes.get(&f.prefix) {
            Some(other) => push(
                "E013",
                Severity::Error,
                1,
                format!("prefix {} is also used by {other}; each feature needs its own prefix", f.prefix),
            ),
            None => {
                seen_prefixes.insert(f.prefix.clone(), path.clone());
            }
        }

        let mut rule_ids = BTreeSet::new();
        for rule in &f.rules {
            if !rule_ids.insert(rule.id.clone()) {
                push("E010", Severity::Error, rule.line, format!("rule {} is defined twice", rule.id));
            }
            if rule.examples.is_empty() && rule.always.is_empty() {
                push(
                    "E003",
                    Severity::Error,
                    rule.line,
                    format!("rule {} has no example and no `Always:`; a rule nobody checks is a wish", rule.id),
                );
            }
            if let Some(h) = hedge_in(&rule.text) {
                push("E004", Severity::Error, rule.line, format!("hedging word `{h}` in rule {}", rule.id));
            }
            for s in rule.always.iter().chain(rule.nots.iter()) {
                if let Some(h) = hedge_in(&s.text) {
                    push("E004", Severity::Error, s.line, format!("hedging word `{h}`"));
                }
            }

            for ex in &rule.examples {
                let label = ex.id.clone().unwrap_or_else(|| format!("example at line {}", ex.line));
                match &ex.id {
                    None => push("E002", Severity::Error, ex.line, format!("{label} has no ID tag; run `exemplar fmt`")),
                    Some(id) => {
                        if !crate::parse::id_re().is_match(id) {
                            push("E011", Severity::Error, ex.line, format!("ID {id} must look like {}-NAME-001", f.prefix));
                        } else if !id.starts_with(&format!("{}-", f.prefix)) {
                            push("E011", Severity::Error, ex.line, format!("ID {id} must start with {}-", f.prefix));
                        }
                        if let Some((p, l)) = seen_ids.get(id) {
                            push("E001", Severity::Error, ex.line, format!("duplicate ID {id} (also {p}:{l})"));
                        } else {
                            seen_ids.insert(id.clone(), (path.clone(), ex.line));
                        }
                    }
                }

                if ex.layers.is_empty() {
                    push("E008", Severity::Error, ex.line, format!("{label} names no layer: add a tag like @api"));
                }
                for layer in &ex.layers {
                    if !known_layers.is_empty() && !known_layers.contains(layer) {
                        push(
                            "E008",
                            Severity::Error,
                            ex.line,
                            format!("unknown layer `{layer}` (exemplar.toml has: {})", known_layers.join(", ")),
                        );
                    }
                }

                // Steps: a When or Then is required; Then after When.
                let has_then = ex.steps.iter().any(|s| s.keyword == Keyword::Then);
                if !has_then {
                    push("E007", Severity::Error, ex.line, format!("{label} has no `Then`"));
                }
                if let Some(first) = ex.steps.first() {
                    if matches!(first.keyword, Keyword::And | Keyword::But) {
                        push("E012", Severity::Error, first.line, "`And`/`But` can't start an example".into());
                    }
                }
                let mut after_then = false;
                for s in &ex.steps {
                    // Tests write each step's words with `{name}` for its values, so a brace in the
                    // spec's own words would be ambiguous.
                    if s.text.contains(['{', '}']) {
                        push(
                            "E015",
                            Severity::Error,
                            s.line,
                            "`{` or `}` in a step: tests name the step's values with `{name}`, so step text can't contain braces"
                                .into(),
                        );
                    }
                    if s.keyword == Keyword::Then {
                        after_then = true;
                    }
                    if after_then {
                        if let Some(h) = hedge_in(&s.text) {
                            push("E004", Severity::Error, s.line, format!("hedging word `{h}` in an outcome"));
                        }
                        let cases = untyped(s, ex);
                        if let Some((_, first)) = cases.first() {
                            let (code, sev) = if opts.require_typed_outcomes {
                                ("E014", Severity::Error)
                            } else {
                                ("W002", Severity::Warning)
                            };
                            let rows: Vec<&str> = cases.iter().filter_map(|(r, _)| r.as_deref()).collect();
                            let which = match rows.len() {
                                0 => String::new(),
                                1 => format!(" in row {}", rows[0]),
                                _ => format!(" in rows {}", rows.join(", ")),
                            };
                            let eg = if rows.len() > 1 { format!(" (row {})", rows[0]) } else { String::new() };
                            push(
                                code,
                                sev,
                                s.line,
                                format!(
                                    "outcome has no typed value{which}, so the gate cannot see what it expects; \
                                     quote the key word, e.g. `{}`{eg}",
                                    quote_hint(first)
                                ),
                            );
                        }
                    }
                }

                // Placeholders and tables.
                let used: BTreeSet<String> = ex
                    .steps
                    .iter()
                    .flat_map(|s| placeholder_re().captures_iter(&s.text).map(|c| c[1].to_string()).collect::<Vec<_>>())
                    .collect();
                match (ex.kind, &ex.table) {
                    (ExampleKind::Single, Some(t)) => {
                        push("E005", Severity::Error, t.line, format!("{label} has a table; use `Scenario Outline:`"))
                    }
                    (ExampleKind::Single, None) => {
                        for p in &used {
                            push("E005", Severity::Error, ex.line, format!("placeholder <{p}> outside a Scenario Outline"));
                        }
                    }
                    (ExampleKind::Table, None) => {
                        push("E005", Severity::Error, ex.line, format!("{label} is a Scenario Outline with no `Examples:` table"))
                    }
                    (ExampleKind::Table, Some(t)) => {
                        if t.headers.first().map(String::as_str) != Some("row") {
                            push("E006", Severity::Error, t.line, "the first column must be `row`".into());
                        }
                        if t.rows.is_empty() {
                            push("E006", Severity::Error, t.line, "the table has no rows".into());
                        }
                        let mut rows = BTreeSet::new();
                        for (i, r) in t.row_ids().iter().enumerate() {
                            if !r.chars().all(|c| c.is_ascii_lowercase()) || r.is_empty() {
                                push("E006", Severity::Error, t.line + 1 + i, format!("row id `{r}` must be lowercase letters"));
                            }
                            if !rows.insert(r.clone()) {
                                push("E006", Severity::Error, t.line + 1 + i, format!("duplicate row `{r}`"));
                            }
                        }
                        for p in &used {
                            if t.column(p).is_none() {
                                push("E005", Severity::Error, ex.line, format!("placeholder <{p}> has no column"));
                            }
                        }
                        for h in t.headers.iter().skip(1) {
                            if !used.contains(h) {
                                push("W001", Severity::Warning, t.line, format!("column `{h}` is never used in a step"));
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse;

    fn codes(src: &str) -> Vec<&'static str> {
        let s = parse("t.feature", src).unwrap();
        lint(&[s], &["api".into(), "unit".into()]).into_iter().map(|f| f.code).collect()
    }

    const OK: &str = "Feature: P\n  Prefix: PICK\n\n  Rule: R1 A slot holds one booking per seat\n    @PICK-SEAT-001 @api\n    Example: X\n      Given 1 booking\n      When a parent books\n      Then the booking is \"pending\"\n";

    #[test]
    fn clean_spec_has_no_findings() {
        assert!(codes(OK).is_empty());
    }

    #[test]
    fn hedging_outside_quotes_only() {
        assert_eq!(codes(&OK.replace("is \"pending\"", "should be \"pending\"")), vec!["E004"]);
        assert!(codes(&OK.replace("is \"pending\"", "shows \"may be short\"")).is_empty());
    }

    #[test]
    fn may_the_month_is_not_a_hedge() {
        for ok in ["dated May 5", "dated 5 May", "due in May for $6", "due on May for 2 boxes", "dated May 05"] {
            assert!(codes(&OK.replace("is \"pending\"", ok)).is_empty(), "{ok}");
        }
        for bad in ["may be \"pending\"", "is \"pending\". May the booking close", "May the booking close at 10:00", "May is \"pending\""] {
            assert_eq!(codes(&OK.replace("is \"pending\"", bad)), vec!["E004"], "{bad}");
        }
    }

    #[test]
    fn braces_in_a_step_are_an_error() {
        assert_eq!(codes(&OK.replace("is \"pending\"", "is \"pending\" {soon}")), vec!["E015"]);
        // Inside quotes too: the test's text is the step's text, quotes and all.
        assert_eq!(codes(&OK.replace("is \"pending\"", "is \"{pending}\"")), vec!["E015"]);
    }

    #[test]
    fn long_ids_are_accepted() {
        assert!(codes(&OK.replace("PICK-SEAT-001", "PICK-1000")).is_empty());
    }

    #[test]
    fn duplicate_prefix_across_files() {
        let a = parse("a.feature", OK).unwrap();
        let b = parse("b.feature", &OK.replace("SEAT-001", "SEAT-002")).unwrap();
        let found = lint(&[a, b], &["api".into()]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, "E013");
        assert_eq!(found[0].path, "b.feature");
        assert!(found[0].message.contains("a.feature"), "{}", found[0].message);
    }

    #[test]
    fn missing_id_unknown_layer_no_then() {
        let src = "Feature: P\n  Prefix: PICK\n\n  Rule: R1 X\n    @web\n    Example: X\n      Given a\n      When b\n";
        assert_eq!(codes(src), vec!["E002", "E008", "E007"]);
    }

    #[test]
    fn placeholders_need_a_table_column() {
        let src = "Feature: P\n  Prefix: PICK\n\n  Rule: R1 X\n    @PICK-A-001 @unit\n    Scenario Outline: X\n      Given <now>\n      Then <ok>\n      Examples:\n        | row | now | extra |\n        | a   | 1   | 2     |\n";
        assert_eq!(codes(src), vec!["E005", "W001"]);
    }

    fn found(src: &str, opts: Options) -> Vec<Finding> {
        lint_with(&[parse("t.feature", src).unwrap()], &["api".into()], opts)
    }

    #[test]
    fn outcome_without_a_typed_value_is_a_warning() {
        let src = OK.replace("is \"pending\"", "is pending");
        let f = found(&src, Options::default());
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].code, &f[0].severity, f[0].line), ("W002", &Severity::Warning, 9));
        assert!(f[0].message.contains("`the booking is \"pending\"`"), "{}", f[0].message);
    }

    #[test]
    fn require_typed_outcomes_makes_it_an_error() {
        let src = OK.replace("is \"pending\"", "is pending");
        let f = found(&src, Options { require_typed_outcomes: true });
        assert_eq!(f.iter().map(|f| (f.code, f.severity.clone())).collect::<Vec<_>>(), vec![("E014", Severity::Error)]);
    }

    #[test]
    fn every_outcome_step_is_checked_and_only_outcomes() {
        // Given/When without values are fine; And/But after the first Then are outcomes.
        let src = OK.replace(
            "      Then the booking is \"pending\"\n",
            "      Then the booking is \"pending\"\n      And 0 seats are left\n      But the parent is told\n      And the slot closes at 10:00\n",
        );
        assert_eq!(found(&src.replace("Given 1 booking", "Given a booking"), Options::default()).iter().map(|f| f.line).collect::<Vec<_>>(), vec![11]);
        for typed in ["costs $6", "on 2026-03-02", "at 15:30", "has 2 left", "is \"refused\""] {
            assert!(codes(&OK.replace("is \"pending\"", typed)).is_empty(), "{typed}");
        }
    }

    #[test]
    fn outlines_are_checked_per_row_after_substitution() {
        let src = "Feature: P\n  Prefix: PICK\n\n  Rule: R1 X\n    @PICK-A-001 @api\n    Scenario Outline: X\n      Given <now>\n      Then the slot is <shown>\n      Examples:\n        | row | now   | shown     |\n        | a   | 15:30 | hidden    |\n        | b   | 15:30 | \"offered\" |\n        | c   | 16:00 | gone      |\n";
        let f = found(src, Options::default());
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].code, "W002");
        assert!(f[0].message.contains("in rows a, c"), "{}", f[0].message);
        assert!(f[0].message.contains("`the slot is \"hidden\"` (row a)"), "{}", f[0].message);
        assert!(codes(&src.replace("hidden   ", "\"hidden\"").replace("gone     ", "\"gone\"  ")).is_empty());
    }

    #[test]
    fn a_placeholder_outside_an_outline_is_only_e005() {
        assert_eq!(codes(&OK.replace("is \"pending\"", "is <state>")), vec!["E005"]);
    }

    #[test]
    fn quote_hint_quotes_the_last_word() {
        assert_eq!(quote_hint("the booking is pending"), "the booking is \"pending\"");
        assert_eq!(quote_hint("the change is refused."), "the change is \"refused\"");
        assert_eq!(quote_hint("refused"), "\"refused\"");
        assert_eq!(quote_hint("le café est fermé"), "le café est \"fermé\"");
    }

    #[test]
    fn rule_without_checks() {
        assert_eq!(codes("Feature: P\n  Prefix: PICK\n\n  Rule: R1 X\n"), vec!["E003"]);
    }
}
