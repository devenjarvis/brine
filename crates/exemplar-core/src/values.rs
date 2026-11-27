//! Typed values found in step text and table cells.
//!
//! Recognized, in this order at any position:
//! - `"quoted text"`  -> string (without the quotes)
//! - `$22.50`, `-$1`   -> money, as integer cents
//! - `2026-03-02`      -> date string
//! - `15:30`           -> time string
//! - `-1`, `24`, `2.5` -> number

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
          | (?P<m>-?\$-?\d+(?:\.\d{1,2})?)
          | (?P<d>\b\d{4}-\d{2}-\d{2}\b)
          | (?P<t>\b\d{1,2}:\d{2}\b)
          | (?P<n>-?\b\d+(?:\.\d+)?\b)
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
    value_re()
        .captures_iter(text)
        .map(|c| {
            if let Some(q) = c.name("q") {
                Value::String(q.as_str().to_string())
            } else if let Some(m) = c.name("m") {
                Value::Money(money_cents(m.as_str()))
            } else if let Some(d) = c.name("d") {
                Value::Date(d.as_str().to_string())
            } else if let Some(t) = c.name("t") {
                Value::Time(t.as_str().to_string())
            } else {
                Value::Number(c.name("n").unwrap().as_str().parse().unwrap_or(0.0))
            }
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
    fn cells() {
        assert_eq!(cell("15:30"), Value::Time("15:30".into()));
        assert_eq!(cell("\"cancels it\""), Value::String("cancels it".into()));
        assert_eq!(cell("09:00, 10:00"), Value::String("09:00, 10:00".into()));
        assert_eq!(cell("hidden"), Value::String("hidden".into()));
        assert_eq!(cell("24"), Value::Number(24.0));
    }
}
