//! Typed values found in step text and table cells.
//!
//! Recognized, in this order at any position:
//! - `"quoted text"`  -> string (without the quotes)
//! - `$22.50`, `-$1`   -> money, as integer cents
//! - `2026-03-02`      -> date string
//! - `15:30`           -> time string
//! - `-1`, `24`, `2.5` -> number
//!
//! Thousands separators are accepted when well-formed (`$1,000`, `1,234.50`):
//! groups of exactly three digits. A `-` directly after a letter or digit is a
//! hyphen or range (`10-12`, `60-minute`), not a minus sign.

use regex::Regex;
use serde::Serialize;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum Value {
    String(String),
    Money(i64),
    Date(String),
    Time(String),
    Number(f64),
}

impl Value {
    /// The value as a JSON literal for generated code: money is cents, dates/times are strings.
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Value::String(s) | Value::Date(s) | Value::Time(s) => serde_json::Value::String(s.clone()),
            Value::Money(c) => serde_json::json!(c),
            Value::Number(n) => {
                if n.fract() == 0.0 && n.abs() < 9.0e15 {
                    serde_json::json!(*n as i64)
                } else {
                    serde_json::json!(n)
                }
            }
        }
    }
}

fn value_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r#"(?x)
            "(?P<q>[^"]*)"
          | (?P<m>-?\$-?(?:\d{1,3}(?:,\d{3})+\b|\d+)(?:\.\d{1,2})?)
          | (?P<d>\b\d{4}-\d{2}-\d{2}\b)
          | (?P<t>\b\d{1,2}:\d{2}\b)
          | (?P<n>-?\b(?:\d{1,3}(?:,\d{3})+\b|\d+)(?:\.\d+)?\b)
        "#,
        )
        .unwrap()
    })
}

fn money_cents(raw: &str) -> i64 {
    let negative = raw.contains('-');
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let (whole, frac) = digits.split_once('.').unwrap_or((&digits, ""));
    let frac = format!("{frac:0<2}");
    let cents = whole.parse::<i64>().unwrap_or(0) * 100 + frac[..2].parse::<i64>().unwrap_or(0);
    if negative {
        -cents
    } else {
        cents
    }
}

/// Every typed value in `text`, in order.
pub fn extract(text: &str) -> Vec<Value> {
    extract_spans(text).into_iter().map(|(_, v)| v).collect()
}

/// Every typed value in `text`, in order, with the byte range of the literal it was read from
/// (a `"quoted"` string's range includes its quotes; a hyphen read as a hyphen is left out).
pub fn extract_spans(text: &str) -> Vec<(std::ops::Range<usize>, Value)> {
    value_re()
        .captures_iter(text)
        .map(|c| {
            // A `-` glued to a preceding word character is a hyphen, not a sign.
            let hyphen = |start: usize| {
                text[..start].chars().next_back().is_some_and(|p| p.is_alphanumeric() || p == '_')
            };
            let whole = c.get(0).unwrap();
            let mut range = whole.range();
            let mut unsigned = |g: regex::Match| -> String {
                match g.as_str().strip_prefix('-') {
                    Some(rest) if hyphen(g.start()) => {
                        range.start = g.start() + 1;
                        rest.to_string()
                    }
                    _ => g.as_str().to_string(),
                }
            };
            let value = if let Some(q) = c.name("q") {
                Value::String(q.as_str().to_string())
            } else if let Some(m) = c.name("m") {
                Value::Money(money_cents(&unsigned(m)))
            } else if let Some(d) = c.name("d") {
                Value::Date(d.as_str().to_string())
            } else if let Some(t) = c.name("t") {
                Value::Time(t.as_str().to_string())
            } else {
                Value::Number(unsigned(c.name("n").unwrap()).replace(',', "").parse().unwrap_or(0.0))
            };
            (range, value)
        })
        .collect()
}

/// A table cell: one typed value when the whole cell is one, else the raw text.
pub fn cell(text: &str) -> Value {
    let found = extract(text);
    if found.len() == 1 {
        let whole = value_re().find(text).map(|m| m.as_str() == text.trim()).unwrap_or(false);
        if whole {
            return found.into_iter().next().unwrap();
        }
    }
    Value::String(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_in_order() {
        let v = extract(r#"Given the troop has 20 Samoas and -1 Thin Mints at 15:30 on 2026-03-02 for $22.50 named "Pat""#);
        assert_eq!(
            v,
            vec![
                Value::Number(20.0),
                Value::Number(-1.0),
                Value::Time("15:30".into()),
                Value::Date("2026-03-02".into()),
                Value::Money(2250),
                Value::String("Pat".into()),
            ]
        );
    }

    #[test]
    fn money_forms() {
        assert_eq!(extract("$6"), vec![Value::Money(600)]);
        assert_eq!(extract("-$1.5"), vec![Value::Money(-150)]);
    }

    #[test]
    fn hyphen_is_not_a_minus() {
        assert_eq!(extract("10-12 items"), vec![Value::Number(10.0), Value::Number(12.0)]);
        assert_eq!(extract("a 60-minute slot"), vec![Value::Number(60.0)]);
        assert_eq!(extract("has -1"), vec![Value::Number(-1.0)]);
        assert_eq!(extract("-1 Samoas"), vec![Value::Number(-1.0)]);
        assert_eq!(extract("from $5-$8"), vec![Value::Money(500), Value::Money(800)]);
    }

    #[test]
    fn thousands_separators() {
        assert_eq!(extract("$1,000"), vec![Value::Money(100000)]);
        assert_eq!(extract("$1,234.50"), vec![Value::Money(123450)]);
        assert_eq!(extract("1,000 boxes"), vec![Value::Number(1000.0)]);
        assert_eq!(extract("-1,000 boxes"), vec![Value::Number(-1000.0)]);
        assert_eq!(extract("1,234,567"), vec![Value::Number(1234567.0)]);
        // Malformed grouping and lists stay separate values.
        assert_eq!(extract("1, 2"), vec![Value::Number(1.0), Value::Number(2.0)]);
        assert_eq!(extract("1,23"), vec![Value::Number(1.0), Value::Number(23.0)]);
        assert_eq!(extract("09:00, 10:00"), vec![Value::Time("09:00".into()), Value::Time("10:00".into())]);
    }

    #[test]
    fn spans_cover_each_literal() {
        let text = r#"the 10:00 slot has 2 seats for "Pat" at a 60-minute $5-$8"#;
        let spans: Vec<&str> = extract_spans(text).into_iter().map(|(r, _)| &text[r]).collect();
        assert_eq!(spans, vec!["10:00", "2", "\"Pat\"", "60", "$5", "$8"]);
    }

    #[test]
    fn cells() {
        assert_eq!(cell("15:30"), Value::Time("15:30".into()));
        assert_eq!(cell("\"cancels it\""), Value::String("cancels it".into()));
        assert_eq!(cell("09:00, 10:00"), Value::String("09:00, 10:00".into()));
        assert_eq!(cell("hidden"), Value::String("hidden".into()));
        assert_eq!(cell("24"), Value::Number(24.0));
    }
}
