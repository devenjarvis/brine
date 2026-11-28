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
//!         .given("the troop has {boxes} Samoas on hand", |t, s| t.set_on_hand("Samoas", s.int("boxes")))
//!         .when("a parent books {boxes} Samoas", |t, s| t.res = Some(t.book(s.int("boxes"))))
//!         .then("the booking is {status}", |t, s| s.assert_eq(t.status(), s.str("status")))
//!         .and("the troop has {left} Samoas on hand", |t, s| s.assert_eq(t.on_hand("Samoas"), s.int("left"))));
//! }
//! ```
//!
//! - Each `.given/.when/.then/.and/.but` binds to the spec's next step, in
//!   order, and gets the world (`&mut W`) and that step (`&Step`: its typed
//!   values, and the assertions). Calling them out of order, or leaving a step
//!   unwritten, fails the test: a test can't silently skip the Then.
//! - The first argument is the step's own words, with `{name}` where the spec
//!   has a typed value (or, in a Scenario Outline, a `<placeholder>`). They must
//!   match the spec's step, so the test reads like the spec and can't drift from
//!   it; a reworded step fails the test until it is reviewed. The accessors read
//!   a value by its name (`s.int("boxes")`) or by its index (`s.int(0)`).
//! - The second argument pins the spec version the test was written against
//!   (the hash `exemplar show` / `exemplar scaffold` print). A pin that is not
//!   the spec's current hash fails the test, and the gate reports it `stale`,
//!   until the test is reviewed against the spec and re-pinned.
//! - An outcome step (a `Then`, and every `And`/`But` after the first `Then`)
//!   must assert through its `Step`: `s.assert_eq`, `s.assert_ne`,
//!   `s.assert`, `s.assert_contains`. One that makes none fails the test.
//!   (Plain `assert!` works, but does not count.)
//! - Each step's facts are reported: assertions made, how many typed values it
//!   has, and which an accessor read (`s.int(0)`, `s.str(1)`, `s.values()`,
//!   ...). The gate's `require_values_read` turns an outcome step that left a
//!   value unread into a gate failure; the test itself does not fail for it.
//! - A failing step's message starts with the step's own words, then shows how
//!   far the scenario got.
//!
//! Results: with `EXEMPLAR_RESULTS_DIR` set, each case writes one record (a
//! JSON line, the format `exemplar gate` and `exemplar seal` read) to its own
//! `.jsonl` file there (`<file>--<case>--<pid>.jsonl`: never replacing another
//! record), with the test's root-relative source file (from `#[track_caller]`,
//! never chosen by the caller) and its
//! steps' facts, and `EXEMPLAR_RUN_ID` as its `run`. `exemplar run -- cargo
//! test` sets both. A relative directory is taken from the nearest
//! `exemplar.toml` at or above the working directory (cargo runs each crate's
//! tests in that crate's directory).

pub mod spec;
mod step;

pub use spec::{ExampleSpec, Keyword, RowSpec, RuleSpec, SlotSpec, StepSpec, Value};
pub use step::{Key, Step};

use std::panic::{self, AssertUnwindSafe, Location};
use std::path::{Path, PathBuf};
use std::time::Instant;

type StepFn<'a, W> = Box<dyn FnOnce(&mut W, &Step) + 'a>;

/// A scenario's step functions, in order, and the world they share.
#[must_use = "pass the steps to scenario() or return them from scenario_rows()"]
pub struct Steps<'a, W> {
    world: W,
    fns: Vec<(Keyword, &'a str, StepFn<'a, W>)>,
}

impl<'a, W> Steps<'a, W> {
    /// Start with the world the steps share (`()` if they share nothing).
    pub fn new(world: W) -> Self {
        Steps { world, fns: vec![] }
    }

    fn push(mut self, k: Keyword, text: &'a str, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.fns.push((k, text, Box::new(f)));
        self
    }

    /// `text`: the step's words, with a `{name}` for each value (see the crate docs).
    pub fn given(self, text: &'a str, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.push(Keyword::Given, text, f)
    }
    pub fn when(self, text: &'a str, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.push(Keyword::When, text, f)
    }
    pub fn then(self, text: &'a str, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.push(Keyword::Then, text, f)
    }
    pub fn and(self, text: &'a str, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.push(Keyword::And, text, f)
    }
    pub fn but(self, text: &'a str, f: impl FnOnce(&mut W, &Step) + 'a) -> Self {
        self.push(Keyword::But, text, f)
    }
}

/// The name the gate matches: `PICK-LEAD-001a@edbb: Title (row a)`. `pinned` is the test's pin.
pub fn test_name(example: &ExampleSpec, pinned: &str, row: Option<&RowSpec>) -> String {
    match row {
        Some(r) => format!("{}{}@{pinned}: {} (row {})", example.id, r.id, example.title, r.id),
        None => format!("{}@{pinned}: {}", example.id, example.title),
    }
}

/// Facts about one step that ran, as reported to the gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepFacts {
    pub index: usize,
    pub keyword: Keyword,
    pub passed: bool,
    /// A `Then`, or an `And`/`But` after the first `Then`.
    pub outcome_step: bool,
    /// Assertions made through the step's `Step`.
    pub assertions: usize,
    /// How many typed values the step has.
    pub values: usize,
    /// Which of them an accessor read.
    pub values_read: Vec<usize>,
}

/// The result of one case: the example, or one row of it.
#[derive(Debug, Clone)]
pub struct CaseResult {
    pub name: String,
    /// `None` when it passed: else the message, starting with the failing step's words.
    pub error: Option<String>,
    /// The steps that ran, in order (none when the case failed before running any).
    pub steps: Vec<StepFacts>,
    pub seconds: f64,
}

impl CaseResult {
    /// `(step, value)` indexes of outcome-step values no accessor read.
    pub fn unread(&self) -> Vec<(usize, usize)> {
        self.steps
            .iter()
            .filter(|s| s.outcome_step)
            .flat_map(|s| (0..s.values).filter(|v| !s.values_read.contains(v)).map(move |v| (s.index, v)))
            .collect()
    }
}

/// How scenarios run and report. `scenario()` uses `Runner::from_env()`.
#[derive(Debug, Clone, Default)]
pub struct Runner {
    /// Write each case's record (one `.jsonl` file per case) here.
    pub results_dir: Option<PathBuf>,
    /// The run the records belong to (`EXEMPLAR_RUN_ID`, set by `exemplar run`).
    pub run_id: Option<String>,
}

impl Runner {
    /// `EXEMPLAR_RESULTS_DIR` and `EXEMPLAR_RUN_ID`.
    pub fn from_env() -> Runner {
        let results_dir = std::env::var_os("EXEMPLAR_RESULTS_DIR").filter(|v| !v.is_empty()).map(|d| {
            let d = PathBuf::from(d);
            if d.is_absolute() {
                d
            } else {
                project_root().unwrap_or_default().join(d)
            }
        });
        let run_id = std::env::var("EXEMPLAR_RUN_ID").ok().filter(|v| !v.is_empty());
        Runner { results_dir, run_id }
    }

    /// Run a single `Example` and return its result (does not panic). Its record names the
    /// caller's source file, from `#[track_caller]`: a test cannot report for another file.
    #[track_caller]
    pub fn run<W>(&self, example: &'static ExampleSpec, pinned: &str, steps: Steps<'_, W>) -> CaseResult {
        self.run_in(example, pinned, steps, Location::caller().file())
    }

    /// Run every row of a `Scenario Outline`, each with the steps `row_steps` builds for it.
    /// Like [`Runner::run`], the records name the caller's source file.
    #[track_caller]
    pub fn run_rows<'a, W>(
        &self,
        example: &'static ExampleSpec,
        pinned: &str,
        row_steps: impl FnMut(&'static RowSpec) -> Steps<'a, W>,
    ) -> Vec<CaseResult> {
        self.run_rows_in(example, pinned, row_steps, Location::caller().file())
    }

    fn run_in<W>(&self, example: &'static ExampleSpec, pinned: &str, steps: Steps<'_, W>, file: &str) -> CaseResult {
        let name = test_name(example, pinned, None);
        let started = Instant::now();
        let mut r = if example.rows.is_some() {
            fail(name, format!("{} is a Scenario Outline: use scenario_rows()", example.id))
        } else {
            run_case(name, example, pinned, example.steps, steps)
        };
        r.seconds = started.elapsed().as_secs_f64();
        self.report(&r, example, pinned, None, file);
        r
    }

    fn run_rows_in<'a, W>(
        &self,
        example: &'static ExampleSpec,
        pinned: &str,
        mut row_steps: impl FnMut(&'static RowSpec) -> Steps<'a, W>,
        file: &str,
    ) -> Vec<CaseResult> {
        let Some(rows) = example.rows else {
            let r = fail(test_name(example, pinned, None), format!("{} is a single Example: use scenario()", example.id));
            self.report(&r, example, pinned, None, file);
            return vec![r];
        };
        let mut out = vec![];
        for row in rows {
            let started = Instant::now();
            let name = test_name(example, pinned, Some(row));
            let mut r = match panic::catch_unwind(AssertUnwindSafe(|| row_steps(row))) {
                Ok(steps) => run_case(name, example, pinned, row.steps, steps),
                Err(p) => fail(name, format!("building the steps for row {} panicked: {}", row.id, payload(&*p))),
            };
            r.seconds = started.elapsed().as_secs_f64();
            self.report(&r, example, pinned, Some(row), file);
            out.push(r);
        }
        out
    }

    fn report(&self, r: &CaseResult, example: &ExampleSpec, pinned: &str, row: Option<&RowSpec>, file: &str) {
        let Some(dir) = &self.results_dir else { return };
        let file = relative_file(file);
        let case = format!("{}{}", example.id, row.map_or("", |r| r.id));
        let line = record(self.run_id.as_deref(), r, example, pinned, row, &file);
        let stem: String = format!("{file}--{case}").chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
        // The process ID keeps test binaries (and processes) from overwriting each other's records.
        if let Err(e) = write_new(dir, &unique(format!("{stem}--{}", std::process::id())), &line) {
            panic!("exemplar-test: could not write results to {} (EXEMPLAR_RESULTS_DIR): {e}", dir.display());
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
        let r = self.run_in(example, pinned, steps, Location::caller().file());
        if let Some(e) = r.error {
            panic!("{}\n{e}", r.name);
        }
    }

    /// `scenario_rows()` with this runner.
    #[track_caller]
    pub fn scenario_rows<'a, W>(&self, example: &'static ExampleSpec, pinned: &str, row_steps: impl FnMut(&'static RowSpec) -> Steps<'a, W>) {
        let results = self.run_rows_in(example, pinned, row_steps, Location::caller().file());
        let failed: Vec<String> =
            results.iter().filter_map(|r| r.error.as_ref().map(|e| format!("{}\n{e}", r.name))).collect();
        if !failed.is_empty() {
            panic!("{} of {} row(s) failed\n\n{}", failed.len(), results.len(), failed.join("\n\n"));
        }
    }
}

fn fail(name: String, error: String) -> CaseResult {
    CaseResult { name, error: Some(error), steps: vec![], seconds: 0.0 }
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
    // Bind: the step functions must match the spec's steps one for one, keyword and words.
    let mut names = vec![];
    for (i, (k, text, _)) in steps.fns.iter().enumerate() {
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
            Some(s) => match spec::check_step_text(s, i, text) {
                Ok(n) => names.push(n),
                Err(e) => return fail(name, e),
            },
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
    let mut facts = vec![];
    let mut seen_then = false;
    for (i, ((_, _, f), names)) in fns.into_iter().zip(names).enumerate() {
        let spec = &spec_steps[i];
        seen_then |= spec.keyword == Keyword::Then;
        let outcome = seen_then;
        let step = Step::new(spec, names);
        let label = format!("{} {}", spec.keyword.as_str().to_uppercase(), spec.text);
        let result = panic::catch_unwind(AssertUnwindSafe(|| f(&mut world, &step)));
        let error = match result {
            Err(p) => Some(payload(&*p)),
            Ok(()) if outcome && step.assertions() == 0 => Some(
                "SpecMismatch: this step made no assertion: an outcome step must assert through its step \
                 (s.assert_eq, s.assert_ne, s.assert, s.assert_contains)"
                    .to_string(),
            ),
            Ok(()) => None,
        };
        facts.push(StepFacts {
            index: i,
            keyword: spec.keyword,
            passed: error.is_none(),
            outcome_step: outcome,
            assertions: step.assertions(),
            values: spec.values.len(),
            values_read: step.read_indices(),
        });
        if let Some(e) = error {
            let trail: Vec<String> = spec_steps
                .iter()
                .enumerate()
                .map(|(j, s)| {
                    let mark = if j < i { "  ok   " } else if j == i { "  FAIL " } else { "       " };
                    format!("{mark}{} {}", s.keyword.as_str().to_uppercase(), s.text)
                })
                .collect();
            return CaseResult { name, error: Some(format!("{label}\n{e}\n\n{}", trail.join("\n"))), steps: facts, seconds: 0.0 };
        }
    }
    CaseResult { name, error: None, steps: facts, seconds: 0.0 }
}

/// The nearest directory at or above the working directory holding `exemplar.toml`.
fn project_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    cwd.ancestors().find(|d| d.join("exemplar.toml").is_file()).map(Path::to_path_buf)
}

/// The test file as the gate wants it, relative to the project root. `file!()` paths are
/// relative to the workspace root, which is the working directory or one of its ancestors.
fn relative_file(file: &str) -> String {
    let p = Path::new(file);
    let abs = if p.is_absolute() {
        Some(p.to_path_buf())
    } else {
        std::env::current_dir().ok().and_then(|cwd| cwd.ancestors().map(|a| a.join(p)).find(|c| c.is_file()))
    };
    if let (Some(abs), Some(root)) = (abs, project_root()) {
        if let Ok(rel) = abs.strip_prefix(&root) {
            return rel.to_string_lossy().replace('\\', "/");
        }
    }
    file.replace('\\', "/")
}

/// A JSON string literal.
fn js(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn opt(s: Option<&str>) -> String {
    s.map_or_else(|| "null".to_string(), js)
}

/// One case's record: a single JSON line in the format `exemplar gate` reads.
pub fn record(run: Option<&str>, r: &CaseResult, example: &ExampleSpec, pinned: &str, row: Option<&RowSpec>, file: &str) -> String {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let steps: Vec<String> = r
        .steps
        .iter()
        .map(|s| {
            let read: Vec<String> = s.values_read.iter().map(|v| v.to_string()).collect();
            format!(
                "{{\"index\":{},\"keyword\":{},\"outcome\":\"{}\",\"outcome_step\":{},\"assertions\":{},\"values\":{},\"values_read\":[{}]}}",
                s.index,
                js(s.keyword.as_str()),
                if s.passed { "passed" } else { "failed" },
                s.outcome_step,
                s.assertions,
                s.values,
                read.join(",")
            )
        })
        .collect();
    format!(
        "{{\"version\":1,\"run\":{},\"sdk\":{},\"case\":{},\"example\":{},\"row\":{},\"pin\":{},\"title\":{},\"file\":{},\"outcome\":\"{}\",\"message\":{},\"at\":{at},\"steps\":[{}]}}\n",
        opt(run),
        js(concat!("exemplar-test ", env!("CARGO_PKG_VERSION"))),
        js(&format!("{}{}", example.id, row.map_or("", |r| r.id))),
        js(example.id),
        opt(row.map(|r| r.id)),
        js(pinned),
        js(example.title),
        js(file),
        if r.error.is_some() { "failed" } else { "passed" },
        js(r.error.as_deref().unwrap_or("")),
        steps.join(",")
    )
}

/// `stem`, or `stem~2`, `stem~3`... when this process already wrote it (two tests claiming one case in one file).
/// `stem` carries the process ID, so no other live process uses it.
fn unique(stem: String) -> String {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static SEEN: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
    let mut seen = SEEN.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    let n = seen.entry(stem.clone()).or_insert(0);
    *n += 1;
    if *n == 1 {
        stem
    } else {
        format!("{stem}~{n}")
    }
}

/// Write `<stem>.jsonl` in `dir` through a temporary file, then rename. Never replaces a record:
/// if the name is taken (an exited process with the same ID wrote it), `<stem>.N.jsonl` is used.
fn write_new(dir: &Path, stem: &str, content: &str) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{stem}.{}.{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&tmp, content)?;
    let mut n = 1;
    loop {
        let target = dir.join(if n == 1 { format!("{stem}.jsonl") } else { format!("{stem}.{n}.jsonl") });
        // hard_link fails when the target exists, unlike rename, so a record is never replaced.
        match std::fs::hard_link(&tmp, &target) {
            Ok(()) => return std::fs::remove_file(&tmp),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(_) => {
                // No hard links on this filesystem: check, then rename.
                if target.exists() {
                    n += 1;
                    continue;
                }
                return std::fs::rename(&tmp, &target);
            }
        }
    }
}
