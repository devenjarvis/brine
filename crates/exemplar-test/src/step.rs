//! `Step`: what each step function gets. Its typed values, and the assertions
//! that count: an outcome step (a `Then`, and every `And`/`But` after it) must
//! make at least one, through this handle.

use crate::spec::{self, StepSpec, Value};
use std::cell::{Cell, RefCell};
use std::fmt::Debug;

pub struct Step {
    spec: &'static StepSpec,
    assertions: Cell<usize>,
    read: RefCell<Vec<bool>>,
}

impl Step {
    pub(crate) fn new(spec: &'static StepSpec) -> Step {
        Step { spec, assertions: Cell::new(0), read: RefCell::new(vec![false; spec.values.len()]) }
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

    /// Value `i` (from 0), whatever its type.
    #[track_caller]
    pub fn value(&self, i: usize) -> Value {
        match self.spec.values.get(i) {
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
        }
    }

    #[track_caller]
    fn wrong(&self, i: usize, want: &str, v: Value) -> ! {
        panic!("value {i} of \"{} {}\" is {}, not {want}: {v:?}", self.spec.keyword.as_str(), self.spec.text, spec::kind(&v))
    }

    /// A `"quoted"` string value.
    #[track_caller]
    pub fn str(&self, i: usize) -> &'static str {
        match self.value(i) {
            Value::String(s) => s,
            v => self.wrong(i, "a string", v),
        }
    }

    /// A number value.
    #[track_caller]
    pub fn num(&self, i: usize) -> f64 {
        match self.value(i) {
            Value::Number(n) => n,
            v => self.wrong(i, "a number", v),
        }
    }

    /// A whole-number value.
    #[track_caller]
    pub fn int(&self, i: usize) -> i64 {
        let n = self.num(i);
        spec::whole(n, || format!("value {i} of \"{} {}\"", self.spec.keyword.as_str(), self.spec.text))
    }

    /// A money value, in integer cents (`$22.50` is `2250`).
    #[track_caller]
    pub fn money(&self, i: usize) -> i64 {
        match self.value(i) {
            Value::Money(c) => c,
            v => self.wrong(i, "money", v),
        }
    }

    /// A date value, as written (`2026-03-02`).
    #[track_caller]
    pub fn date(&self, i: usize) -> &'static str {
        match self.value(i) {
            Value::Date(s) => s,
            v => self.wrong(i, "a date", v),
        }
    }

    /// A time value, as written (`15:30`).
    #[track_caller]
    pub fn time(&self, i: usize) -> &'static str {
        match self.value(i) {
            Value::Time(s) => s,
            v => self.wrong(i, "a time", v),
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
