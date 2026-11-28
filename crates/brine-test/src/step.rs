//! `Step`: what each step function gets. Its typed values, and the assertions
//! that count: an outcome step (a `Then`, and every `And`/`But` after it) must
//! make at least one, through this handle.

use crate::spec::{self, StepSpec, Value};
use std::cell::{Cell, RefCell};
use std::fmt::Debug;

pub struct Step {
    spec: &'static StepSpec,
    /// The test's names for the step's slots, in order.
    names: Vec<String>,
    assertions: Cell<usize>,
    read: RefCell<Vec<bool>>,
}

/// Which value an accessor reads: a `{name}` from the test's step text, or an index into
/// [`Step::values`].
#[derive(Debug, Clone, Copy)]
pub enum Key<'k> {
    Name(&'k str),
    Index(usize),
}

impl<'k> From<&'k str> for Key<'k> {
    fn from(n: &'k str) -> Self {
        Key::Name(n)
    }
}

impl From<usize> for Key<'_> {
    fn from(i: usize) -> Self {
        Key::Index(i)
    }
}

impl std::fmt::Display for Key<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Key::Name(n) => write!(f, "{{{n}}}"),
            Key::Index(i) => write!(f, "value {i}"),
        }
    }
}

impl Step {
    pub(crate) fn new(spec: &'static StepSpec, names: Vec<String>) -> Step {
        Step { spec, names, assertions: Cell::new(0), read: RefCell::new(vec![false; spec.values.len()]) }
    }

    pub(crate) fn assertions(&self) -> usize {
        self.assertions.get()
    }

    /// Indexes of values an accessor read.
    pub(crate) fn read_indices(&self) -> Vec<usize> {
        self.read.borrow().iter().enumerate().filter(|(_, r)| **r).map(|(i, _)| i).collect()
    }

    pub fn spec(&self) -> &'static StepSpec {
        self.spec
    }

    /// The step's words, as in the spec (row cells filled in).
    pub fn text(&self) -> &'static str {
        self.spec.text
    }

    /// Every typed value, in order. Counts as reading all of them.
    pub fn values(&self) -> &'static [Value] {
        self.read.borrow_mut().iter_mut().for_each(|r| *r = true);
        self.spec.values
    }

    /// A value, whatever its type: by its `{name}` in the test's text, or by index (from 0).
    /// A name reads every typed value in its slot (a table cell like `09:00, 10:00` holds two).
    #[track_caller]
    pub fn value<'k>(&self, key: impl Into<Key<'k>>) -> Value {
        match key.into() {
            Key::Index(i) => match self.spec.values.get(i) {
                Some(v) => {
                    self.read.borrow_mut()[i] = true;
                    *v
                }
                None => panic!(
                    "\"{} {}\" has {} value(s), so there is no value {i}: {:?}",
                    self.spec.keyword.as_str(),
                    self.spec.text,
                    self.spec.values.len(),
                    self.spec.values
                ),
            },
            Key::Name(n) => match self.names.iter().position(|x| x == n) {
                Some(k) => {
                    let slot = &self.spec.slots[k];
                    let mut read = self.read.borrow_mut();
                    for &r in slot.reads {
                        read[r] = true;
                    }
                    slot.value
                }
                None => panic!(
                    "the test's text for \"{} {}\" has no {{{n}}} (it names: {})",
                    self.spec.keyword.as_str(),
                    self.spec.text,
                    if self.names.is_empty() { "nothing".to_string() } else { self.names.iter().map(|x| format!("{{{x}}}")).collect::<Vec<_>>().join(", ") }
                ),
            },
        }
    }

    #[track_caller]
    fn wrong(&self, key: Key, want: &str, v: Value) -> ! {
        panic!("{key} of \"{} {}\" is {}, not {want}: {v:?}", self.spec.keyword.as_str(), self.spec.text, spec::kind(&v))
    }

    /// A `"quoted"` string value.
    #[track_caller]
    pub fn str<'k>(&self, key: impl Into<Key<'k>>) -> &'static str {
        let key = key.into();
        match self.value(key) {
            Value::String(s) => s,
            v => self.wrong(key, "a string", v),
        }
    }

    /// A number value.
    #[track_caller]
    pub fn num<'k>(&self, key: impl Into<Key<'k>>) -> f64 {
        let key = key.into();
        match self.value(key) {
            Value::Number(n) => n,
            v => self.wrong(key, "a number", v),
        }
    }

    /// A whole-number value.
    #[track_caller]
    pub fn int<'k>(&self, key: impl Into<Key<'k>>) -> i64 {
        let key = key.into();
        let n = self.num(key);
        spec::whole(n, || format!("{key} of \"{} {}\"", self.spec.keyword.as_str(), self.spec.text))
    }

    /// A money value, in integer cents (`$22.50` is `2250`).
    #[track_caller]
    pub fn money<'k>(&self, key: impl Into<Key<'k>>) -> i64 {
        let key = key.into();
        match self.value(key) {
            Value::Money(c) => c,
            v => self.wrong(key, "money", v),
        }
    }

    /// A date value, as written (`2026-03-02`).
    #[track_caller]
    pub fn date<'k>(&self, key: impl Into<Key<'k>>) -> &'static str {
        let key = key.into();
        match self.value(key) {
            Value::Date(s) => s,
            v => self.wrong(key, "a date", v),
        }
    }

    /// A time value, as written (`15:30`).
    #[track_caller]
    pub fn time<'k>(&self, key: impl Into<Key<'k>>) -> &'static str {
        let key = key.into();
        match self.value(key) {
            Value::Time(s) => s,
            v => self.wrong(key, "a time", v),
        }
    }

    fn count(&self) {
        self.assertions.set(self.assertions.get() + 1);
    }

    /// Fails unless `left == right`.
    #[track_caller]
    pub fn assert_eq<L, R>(&self, left: L, right: R)
    where
        L: PartialEq<R> + Debug,
        R: Debug,
    {
        self.count();
        if left != right {
            panic!("assertion `left == right` failed\n  left: {left:?}\n right: {right:?}");
        }
    }

    /// Fails if `left == right`.
    #[track_caller]
    pub fn assert_ne<L, R>(&self, left: L, right: R)
    where
        L: PartialEq<R> + Debug,
        R: Debug,
    {
        self.count();
        if left == right {
            panic!("assertion `left != right` failed\n  left: {left:?}\n right: {right:?}");
        }
    }

    /// Fails unless `cond`; `what` says what was expected.
    #[track_caller]
    pub fn assert(&self, cond: bool, what: impl std::fmt::Display) {
        self.count();
        if !cond {
            panic!("assertion failed: {what}");
        }
    }

    /// Fails unless `haystack` contains `needle`.
    #[track_caller]
    pub fn assert_contains(&self, haystack: impl AsRef<str>, needle: impl AsRef<str>) {
        self.count();
        let (h, n) = (haystack.as_ref(), needle.as_ref());
        if !h.contains(n) {
            panic!("assertion failed: text does not contain {n:?}\n  text: {h:?}");
        }
    }
}
