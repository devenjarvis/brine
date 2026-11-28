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
    /// The step's words with `{}` for each slot; a test writes them with a name in each `{}`.
    pub pattern: &'static str,
    /// One per `{}` in `pattern`, in order.
    pub slots: &'static [SlotSpec],
}

/// What a `{name}` in a test's step text reads.
#[derive(Debug, Clone, Copy)]
pub struct SlotSpec {
    /// The typed value; for a placeholder, its row's cell (typed when the whole cell is one
    /// value, else its text).
    pub value: Value,
    /// The indexes in `values` that this slot holds: reading the slot reads them.
    pub reads: &'static [usize],
}

/// The `{}`-pattern of a test's step text, and the names in it.
pub fn parse_step_text(text: &str) -> (String, Vec<String>) {
    let mut pattern = String::new();
    let mut names = vec![];
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        match rest[open + 1..].find(['{', '}']) {
            Some(close) if rest.as_bytes()[open + 1 + close] == b'}' => {
                pattern.push_str(&rest[..open]);
                pattern.push_str("{}");
                names.push(rest[open + 1..open + 1 + close].to_string());
                rest = &rest[open + 2 + close..];
            }
            _ => {
                pattern.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    pattern.push_str(rest);
    (pattern, names)
}

fn is_name(n: &str) -> bool {
    let mut c = n.chars();
    c.next().is_some_and(|f| f.is_ascii_alphabetic() || f == '_') && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
}

/// Check a test's words for a step against the spec's, and return the slot names: the test
/// must name every slot, once each, and match every other word exactly.
pub fn check_step_text(step: &StepSpec, index: usize, text: &str) -> Result<Vec<String>, String> {
    let (pattern, names) = parse_step_text(text);
    let problem = if pattern != step.pattern {
        Some("its words differ from the spec".to_string())
    } else if let Some(bad) = names.iter().find(|n| !is_name(n)) {
        Some(format!("{{{bad}}} is not a name (letters, digits and _)"))
    } else {
        names.iter().enumerate().find(|(i, n)| names[..*i].contains(n)).map(|(_, n)| format!("{{{n}}} is used twice"))
    };
    match problem {
        None => Ok(names),
        Some(p) => Err(format!(
            "SpecMismatch: step {} is \"{} {}\", but the test's text for it, {text:?}, doesn't match: {p}.\n\
             The test's text is the spec's step with a {{name}} for each value:\n  {:?}\n\
             If the spec changed, review this step's code against its new words before updating them.",
            index + 1,
            step.keyword.as_str(),
            step.text,
            step.pattern.replace("{}", "{?}")
        )),
    }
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
