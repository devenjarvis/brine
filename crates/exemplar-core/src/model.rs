//! The parsed shape of a spec (`.feature`) file.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Spec {
    /// Path the spec was read from (as given).
    pub path: String,
    pub feature: Feature,
}

#[derive(Debug, Clone, Serialize)]
pub struct Feature {
    /// Short prefix, e.g. `PICK`. Example IDs start with it.
    pub prefix: String,
    pub title: String,
    pub description: Vec<String>,
    pub terms: Vec<Term>,
    pub rules: Vec<Rule>,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Term {
    pub name: String,
    pub definition: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Rule {
    /// e.g. `R1`
    pub id: String,
    pub text: String,
    pub always: Vec<Statement>,
    pub nots: Vec<Statement>,
    pub examples: Vec<Example>,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Statement {
    pub text: String,
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExampleKind {
    /// `Example:` (or `Scenario:`): one concrete case.
    Single,
    /// `Scenario Outline:`: a step template plus an `Examples:` table of rows.
    Table,
}

#[derive(Debug, Clone, Serialize)]
pub struct Example {
    /// `None` until `exemplar fmt` assigns one.
    pub id: Option<String>,
    pub kind: ExampleKind,
    pub layers: Vec<String>,
    pub title: String,
    pub steps: Vec<Step>,
    pub table: Option<Table>,
    /// The `Example:` / `Scenario Outline:` line.
    pub line: usize,
    /// The tag line above it (`@PICK-SEAT-001 @api`), if any.
    pub tag_line: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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

    pub fn parse(word: &str) -> Option<Keyword> {
        match word {
            "Given" => Some(Keyword::Given),
            "When" => Some(Keyword::When),
            "Then" => Some(Keyword::Then),
            "And" => Some(Keyword::And),
            "But" => Some(Keyword::But),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub keyword: Keyword,
    pub text: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub line: usize,
}

impl Table {
    /// Row IDs: the first column, which must be `row`.
    pub fn row_ids(&self) -> Vec<String> {
        self.rows.iter().map(|r| r.first().cloned().unwrap_or_default()).collect()
    }

    pub fn column(&self, name: &str) -> Option<usize> {
        self.headers.iter().position(|h| h == name)
    }
}
