//! exemplar-test: Given/When/Then for `cargo test`, driven by modules that
//! `exemplar gen rust` generates from a spec.
//!
//! ```ignore
//! include!("../../../specs/booking.gen.rs"); // defines `mod pick`
//! use exemplar_test::{scenario, Steps};
//!
//! #[test]
//! fn pick_inv_002() {
//!     scenario(&pick::PICK_INV_002, "85fe", Steps::new(Troop::default())
//!         .given(|t, s| t.set_on_hand("Samoas", s.int(0)))
//!         .when(|t, s| t.res = Some(t.book(s.int(0))))
//!         .then(|t, s| s.assert_eq(t.status(), "pending"))
//!         .and(|t, s| s.assert_eq(t.on_hand("Samoas"), s.int(0))));
//! }
//! ```
//!
//! - Each `.given/.when/.then/.and/.but` binds to the spec's next step, in
//!   order, and gets the world (`&mut W`) and that step (`&Step`: its typed
//!   values, and the assertions). Calling them out of order, or leaving a step
//!   unwritten, fails the test: a test can't silently skip the Then.
//! - The second argument pins the spec version the test was written against
//!   (the hash `exemplar show` / `exemplar scaffold` print). A pin that is not
//!   the spec's current hash fails the test, and the gate reports it `stale`,
//!   until the test is reviewed against the spec and re-pinned.
//! - An outcome step (a `Then`, and every `And`/`But` after the first `Then`)
//!   must assert through its `Step`: `s.assert_eq`, `s.assert_ne`,
//!   `s.assert`, `s.assert_contains`. One that makes none fails the test.
//!   (Plain `assert!` works, but does not count.)
//! - An outcome step that never reads one of its values (`s.int(0)`,
//!   `s.str(1)`, `s.values()`, ...) is noted in the report. With
//!   `EXEMPLAR_STRICT_VALUES=1` it fails the test instead.
//! - A failing step's message starts with the step's own words, then shows how
//!   far the scenario got.
//!
//! Results: with `EXEMPLAR_JUNIT_DIR` set, each case writes one JUnit file
//! there, named `<ID>[row]@<pinned hash>: <title>` with the test's source file,
//! which is what `exemplar gate` and `exemplar seal` read. A relative directory
//! is taken from the nearest `exemplar.toml` at or above the working directory
//! (cargo runs each crate's tests in that crate's directory). Clear the
//! directory before a run: a test you delete leaves its last file behind.

pub mod spec;
mod step;

pub use spec::{ExampleSpec, Keyword, RowSpec, RuleSpec, StepSpec, Value};
pub use step::Step;

use std::panic::{self, AssertUnwindSafe, Location};
use std::path::{Path, PathBuf};
use std::time::Instant;

type StepFn<'a, W> = Box<dyn FnOnce(&mut W, &Step) + 'a>;

/// A scenario's step functions, in order, and the world they share.
#[must_use = "pass the steps to scenario() or return them from scenario_rows()"]
pub struct Steps<'a, W> {
    world: W,
    fns: Vec<(Keyword, StepFn<'a, W>)>,
}

impl<'a, W> Steps<'a, W> {
    /// Start with the world the steps share (`()` if they share nothing).
    pub fn new(world: W) -> Self {
        Steps { world, fns: vec![] }
    }

    fn push(mut self, k: Keyword, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.fns.push((k, Box::new(f)));
        self
    }

    pub fn given(self, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.push(Keyword::Given, f)
    }
    pub fn when(self, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.push(Keyword::When, f)
    }
    pub fn then(self, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.push(Keyword::Then, f)
    }
    pub fn and(self, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.push(Keyword::And, f)
    }
    pub fn but(self, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.push(Keyword::But, f)
    }
}

/// The name the gate matches: `PICK-LEAD-001a@edbb: Title (row a)`. `pinned` is the test's pin.
pub fn test_name(example: &ExampleSpec, pinned: &str, row: Option<&RowSpec>) -> String {
    match row {
        Some(r) => format!("{}{}@{pinned}: {} (row {})", example.id, r.id, example.title, r.id),
        None => format!("{}@{pinned}: {}", example.id, example.title),
    }
}

/// The result of one case: the example, or one row of it.
#[derive(Debug, Clone)]
pub struct CaseResult {
    pub name: String,
    /// `None` when it passed: else the message, starting with the failing step's words.
    pub error: Option<String>,
    /// Outcome-step values no accessor read: `"THEN <text>: value 0 (Number(2.0))"`.
    pub unread: Vec<String>,
    pub seconds: f64,
}

/// How scenarios run and report. `scenario()` uses `Runner::from_env()`.
#[derive(Debug, Clone, Default)]
pub struct Runner {
    /// Write one JUnit file per case here.
    pub junit_dir: Option<PathBuf>,
    /// Fail an outcome step that leaves one of its values unread.
    pub strict_values: bool,
}

impl Runner {
    /// `EXEMPLAR_JUNIT_DIR` and `EXEMPLAR_STRICT_VALUES`.
    pub fn from_env() -> Runner {
        let junit_dir = std::env::var_os("EXEMPLAR_JUNIT_DIR").filter(|v| !v.is_empty()).map(|d| {
            let d = PathBuf::from(d);
            if d.is_absolute() {
                d
            } else {
                project_root().unwrap_or_default().join(d)
            }
        });
        let strict_values = std::env::var("EXEMPLAR_STRICT_VALUES").is_ok_and(|v| !v.is_empty() && v != "0");
        Runner { junit_dir, strict_values }
    }

    /// Run a single `Example`; `file` is the test's source file. Returns its result (does not panic).
    pub fn run<W>(&self, example: &'static ExampleSpec, pinned: &str, steps: Steps<'_, W>, file: &str) -> CaseResult {
        let name = test_name(example, pinned, None);
        let started = Instant::now();
        let mut r = if example.rows.is_some() {
            fail(name, format!("{} is a Scenario Outline: use scenario_rows()", example.id))
        } else {
            run_case(name, example, pinned, example.steps, steps, self.strict_values)
        };
        r.seconds = started.elapsed().as_secs_f64();
        self.report(&r, example, None, file);
        r
    }

    /// Run every row of a `Scenario Outline`, each with the steps `row_steps` builds for it.
    pub fn run_rows<'a, W>(
        &self,
        example: &'static ExampleSpec,
        pinned: &str,
        mut row_steps: impl FnMut(&'static RowSpec) -> Steps<'a, W>,
        file: &str,
    ) -> Vec<CaseResult> {
        let Some(rows) = example.rows else {
            let r = fail(test_name(example, pinned, None), format!("{} is a single Example: use scenario()", example.id));
            self.report(&r, example, None, file);
            return vec![r];
        };
        let mut out = vec![];
        for row in rows {
            let started = Instant::now();
            let name = test_name(example, pinned, Some(row));
            let mut r = match panic::catch_unwind(AssertUnwindSafe(|| row_steps(row))) {
                Ok(steps) => run_case(name, example, pinned, row.steps, steps, self.strict_values),
                Err(p) => fail(name, format!("building the steps for row {} panicked: {}", row.id, payload(&*p))),
            };
            r.seconds = started.elapsed().as_secs_f64();
            self.report(&r, example, Some(row), file);
            out.push(r);
        }
        out
    }

    fn report(&self, r: &CaseResult, example: &ExampleSpec, row: Option<&RowSpec>, file: &str) {
        let Some(dir) = &self.junit_dir else { return };
        let file = relative_file(file);
        let case = format!("{}{}", example.id, row.map_or("", |r| r.id));
        let xml = junit(r, &file);
        let stem: String = format!("{file}--{case}").chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
        if let Err(e) = write_atomic(dir, &format!("{stem}.xml"), &xml) {
            panic!("exemplar-test: could not write results to {} (EXEMPLAR_JUNIT_DIR): {e}", dir.display());
        }
    }
}

/// One test for a single `Example`. Panics (failing the test) if the case fails.
#[track_caller]
pub fn scenario<W>(example: &'static ExampleSpec, pinned: &str, steps: Steps<'_, W>) {
    Runner::from_env().scenario(example, pinned, steps)
}

/// One case per row of a `Scenario Outline`, all in this test. Every row runs;
/// the test fails if any row does.
#[track_caller]
pub fn scenario_rows<'a, W>(example: &'static ExampleSpec, pinned: &str, row_steps: impl FnMut(&'static RowSpec) -> Steps<'a, W>) {
    Runner::from_env().scenario_rows(example, pinned, row_steps)
}

impl Runner {
    /// `scenario()` with this runner.
    #[track_caller]
    pub fn scenario<W>(&self, example: &'static ExampleSpec, pinned: &str, steps: Steps<'_, W>) {
        let r = self.run(example, pinned, steps, Location::caller().file());
        if let Some(e) = r.error {
            panic!("{}\n{e}", r.name);
        }
    }

    /// `scenario_rows()` with this runner.
    #[track_caller]
    pub fn scenario_rows<'a, W>(&self, example: &'static ExampleSpec, pinned: &str, row_steps: impl FnMut(&'static RowSpec) -> Steps<'a, W>) {
        let results = self.run_rows(example, pinned, row_steps, Location::caller().file());
        let failed: Vec<String> =
            results.iter().filter_map(|r| r.error.as_ref().map(|e| format!("{}\n{e}", r.name))).collect();
        if !failed.is_empty() {
            panic!("{} of {} row(s) failed\n\n{}", failed.len(), results.len(), failed.join("\n\n"));
        }
    }
}

fn fail(name: String, error: String) -> CaseResult {
    CaseResult { name, error: Some(error), unread: vec![], seconds: 0.0 }
}

fn payload(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "(non-string panic)".into()
    }
}

fn run_case<W>(
    name: String,
    example: &ExampleSpec,
    pinned: &str,
    spec_steps: &'static [StepSpec],
    steps: Steps<'_, W>,
    strict_values: bool,
) -> CaseResult {
    if pinned != example.hash {
        return fail(
            name,
            format!(
                "SpecMismatch: {}: the spec changed since this test was written (pinned {pinned}, current {}). \
                 Review the test against the spec (`exemplar checklist {}`), then re-pin it to \"{}\".",
                example.id, example.hash, example.id, example.hash
            ),
        );
    }
    // Bind: the step functions must match the spec's steps one for one.
    for (i, (k, _)) in steps.fns.iter().enumerate() {
        match spec_steps.get(i) {
            None => {
                return fail(
                    name,
                    format!(
                        "SpecMismatch: .{}() has no matching step: the spec has {} step(s). Regenerate the test from the spec.",
                        k.method(),
                        spec_steps.len()
                    ),
                )
            }
            Some(s) if s.keyword != *k => {
                return fail(
                    name,
                    format!(
                        "SpecMismatch: step {} is \"{} {}\", so it needs .{}(), not .{}()",
                        i + 1,
                        s.keyword.as_str(),
                        s.text,
                        s.keyword.method(),
                        k.method()
                    ),
                )
            }
            Some(_) => {}
        }
    }
    if steps.fns.len() < spec_steps.len() {
        let missing: Vec<String> =
            spec_steps[steps.fns.len()..].iter().map(|s| format!("  {} {}", s.keyword.as_str(), s.text)).collect();
        return fail(
            name,
            format!("SpecMismatch: {} step(s) have no code yet:\n{}", spec_steps.len() - steps.fns.len(), missing.join("\n")),
        );
    }

    let Steps { mut world, fns } = steps;
    let mut unread = vec![];
    let mut seen_then = false;
    for (i, (_, f)) in fns.into_iter().enumerate() {
        let spec = &spec_steps[i];
        seen_then |= spec.keyword == Keyword::Then;
        let outcome = seen_then;
        let step = Step::new(spec);
        let label = format!("{} {}", spec.keyword.as_str().to_uppercase(), spec.text);
        let result = panic::catch_unwind(AssertUnwindSafe(|| f(&mut world, &step)));
        let mut error = match result {
            Err(p) => Some(payload(&*p)),
            Ok(()) if outcome && step.assertions() == 0 => Some(
                "SpecMismatch: this step made no assertion: an outcome step must assert through its step \
                 (s.assert_eq, s.assert_ne, s.assert, s.assert_contains)"
                    .to_string(),
            ),
            Ok(()) => None,
        };
        if outcome {
            let missed: Vec<String> = step.unread().into_iter().map(|v| format!("value {v} ({:?})", spec.values[v])).collect();
            if error.is_none() && strict_values && !missed.is_empty() {
                error = Some(format!(
                    "SpecMismatch: this step never read {} (EXEMPLAR_STRICT_VALUES): an outcome step must check the spec's values",
                    missed.join(", ")
                ));
            }
            unread.extend(missed.into_iter().map(|m| format!("{label}: {m}")));
        }
        if let Some(e) = error {
            let trail: Vec<String> = spec_steps
                .iter()
                .enumerate()
                .map(|(j, s)| {
                    let mark = if j < i { "  ok   " } else if j == i { "  FAIL " } else { "       " };
                    format!("{mark}{} {}", s.keyword.as_str().to_uppercase(), s.text)
                })
                .collect();
            return CaseResult { name, error: Some(format!("{label}\n{e}\n\n{}", trail.join("\n"))), unread, seconds: 0.0 };
        }
    }
    CaseResult { name, error: None, unread, seconds: 0.0 }
}

/// The nearest directory at or above the working directory holding `exemplar.toml`.
fn project_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    cwd.ancestors().find(|d| d.join("exemplar.toml").is_file()).map(Path::to_path_buf)
}

/// The test file as the gate wants it: relative to the project root when it is absolute.
fn relative_file(file: &str) -> String {
    let p = Path::new(file);
    if p.is_absolute() {
        if let Some(rel) = project_root().and_then(|r| p.strip_prefix(r).ok().map(Path::to_path_buf)) {
            return rel.to_string_lossy().replace('\\', "/");
        }
    }
    file.replace('\\', "/")
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\n' => o.push_str("&#10;"),
            '\t' | '\r' => o.push(c),
            c if (c as u32) < 0x20 => {}
            c => o.push(c),
        }
    }
    o
}

fn junit(r: &CaseResult, file: &str) -> String {
    let failures = usize::from(r.error.is_some());
    let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    x.push_str(&format!(
        "<testsuites tests=\"1\" failures=\"{failures}\">\n<testsuite name=\"exemplar-test\" tests=\"1\" failures=\"{failures}\" skipped=\"0\">\n"
    ));
    x.push_str(&format!(
        "<testcase name=\"{}\" classname=\"{}\" file=\"{}\" time=\"{:.3}\">\n",
        esc(&r.name),
        esc(file),
        esc(file),
        r.seconds
    ));
    if let Some(e) = &r.error {
        let first = e.lines().next().unwrap_or("");
        x.push_str(&format!("<failure message=\"{}\">{}</failure>\n", esc(first), esc(e)));
    }
    if !r.unread.is_empty() {
        let lines: Vec<String> = r.unread.iter().map(|u| format!("exemplar: unread value: {u}")).collect();
        x.push_str(&format!("<system-out>{}</system-out>\n", esc(&lines.join("\n"))));
    }
    x.push_str("</testcase>\n</testsuite>\n</testsuites>\n");
    x
}

fn write_atomic(dir: &Path, name: &str, content: &str) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, dir.join(name))
}
