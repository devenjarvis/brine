//! The shapes `exemplar gen rust` writes: one `ExampleSpec` const per example.
//! Everything is `&'static`, so a generated module is plain consts.

/// A typed value from step text or a table cell. Money is integer cents; dates
/// and times are the strings written in the spec.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    String(&'static str),
    Money(i64),
    Date(&'static str),
    Time(&'static str),
    Number(f64),
}

impl Value {
    fn kind(&self) -> &'static str {
        match self {
            Value::String(_) => "a string",
            Value::Money(_) => "money",
            Value::Date(_) => "a date",
            Value::Time(_) => "a time",
            Value::Number(_) => "a number",
        }
    }

    /// The value as text: strings, dates and times as written; numbers and money (cents) formatted.
    pub fn text(&self) -> String {
        match self {
            Value::String(s) | Value::Date(s) | Value::Time(s) => s.to_string(),
            Value::Money(c) => c.to_string(),
            Value::Number(n) => n.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keyword {
    Given,
    When,
    Then,
    And,
    But,
}

impl Keyword {
    pub fn as_str(&self) -> &'static str {
        match self {
            Keyword::Given => "Given",
            Keyword::When => "When",
            Keyword::Then => "Then",
            Keyword::And => "And",
            Keyword::But => "But",
        }
    }

    pub(crate) fn method(&self) -> &'static str {
        match self {
            Keyword::Given => "given",
            Keyword::When => "when",
            Keyword::Then => "then",
            Keyword::And => "and",
            Keyword::But => "but",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StepSpec {
    pub keyword: Keyword,
    pub text: &'static str,
    pub values: &'static [Value],
}

#[derive(Debug, Clone, Copy)]
pub struct RuleSpec {
    pub id: &'static str,
    pub text: &'static str,
}

/// One row of a `Scenario Outline`'s `Examples:` table: its ID, its typed cells
/// (by column, without `row`), and the template's steps with the cells filled in.
#[derive(Debug, Clone, Copy)]
pub struct RowSpec {
    pub id: &'static str,
    pub values: &'static [(&'static str, Value)],
    pub steps: &'static [StepSpec],
}

impl RowSpec {
    /// The cell in `column`. Panics, naming the columns, if there is none.
    #[track_caller]
    pub fn get(&self, column: &str) -> Value {
        match self.values.iter().find(|(c, _)| *c == column) {
            Some((_, v)) => *v,
            None => {
                let cols: Vec<&str> = self.values.iter().map(|(c, _)| *c).collect();
                panic!("row {} has no column `{column}` (columns: {})", self.id, cols.join(", "))
            }
        }
    }

    /// A string cell (also a date or time, as written).
    #[track_caller]
    pub fn str(&self, column: &str) -> &'static str {
        match self.get(column) {
            Value::String(s) | Value::Date(s) | Value::Time(s) => s,
            v => panic!("row {} column `{column}` is {}, not text: {v:?}", self.id, v.kind()),
        }
    }

    /// A number cell.
    #[track_caller]
    pub fn num(&self, column: &str) -> f64 {
        match self.get(column) {
            Value::Number(n) => n,
            v => panic!("row {} column `{column}` is {}, not a number: {v:?}", self.id, v.kind()),
        }
    }

    /// A whole-number cell.
    #[track_caller]
    pub fn int(&self, column: &str) -> i64 {
        whole(self.num(column), || format!("row {} column `{column}`", self.id))
    }

    /// A money cell, in cents.
    #[track_caller]
    pub fn money(&self, column: &str) -> i64 {
        match self.get(column) {
            Value::Money(c) => c,
            v => panic!("row {} column `{column}` is {}, not money: {v:?}", self.id, v.kind()),
        }
    }
}

#[track_caller]
pub(crate) fn whole(n: f64, what: impl FnOnce() -> String) -> i64 {
    if n.fract() != 0.0 || n.abs() >= 9.0e15 {
        panic!("{} is {n}, not a whole number", what());
    }
    n as i64
}

pub(crate) fn kind(v: &Value) -> &'static str {
    v.kind()
}

#[derive(Debug, Clone, Copy)]
pub struct ExampleSpec {
    pub id: &'static str,
    pub hash: &'static str,
    /// The feature's `Prefix:`.
    pub feature: &'static str,
    /// Root-relative path of the `.feature` file.
    pub spec: &'static str,
    pub rule: RuleSpec,
    pub title: &'static str,
    pub layers: &'static [&'static str],
    /// The steps; for a `Scenario Outline`, the template (each row has its own, filled in).
    pub steps: &'static [StepSpec],
    pub rows: Option<&'static [RowSpec]>,
}
