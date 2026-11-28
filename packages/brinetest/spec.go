package brinetest

import (
	"fmt"
	"math"
	"strconv"
	"strings"
)

// Kind is the type of a typed value.
type Kind int

const (
	KindString Kind = iota
	KindMoney
	KindDate
	KindTime
	KindNumber
)

// String names the kind as messages do: "a string", "money", "a date", "a time", "a number".
func (k Kind) String() string {
	switch k {
	case KindString:
		return "a string"
	case KindMoney:
		return "money"
	case KindDate:
		return "a date"
	case KindTime:
		return "a time"
	case KindNumber:
		return "a number"
	}
	return fmt.Sprintf("Kind(%d)", int(k))
}

// Value is a typed value from a step's text or a table cell. Money is integer cents; dates
// and times are the strings written in the spec.
type Value struct {
	kind  Kind
	text  string
	num   float64
	cents int64
}

// String is a "quoted" string value.
func String(s string) Value { return Value{kind: KindString, text: s} }

// Money is a money value in integer cents ($22.50 is Money(2250)).
func Money(cents int64) Value { return Value{kind: KindMoney, cents: cents} }

// Date is a date value as written (2026-03-02).
func Date(s string) Value { return Value{kind: KindDate, text: s} }

// Time is a time value as written (15:30).
func Time(s string) Value { return Value{kind: KindTime, text: s} }

// Number is a number value.
func Number(n float64) Value { return Value{kind: KindNumber, num: n} }

// Kind is the value's type.
func (v Value) Kind() Kind { return v.kind }

// Text is the value as text: strings, dates and times as written; numbers and money (cents) formatted.
func (v Value) Text() string {
	switch v.kind {
	case KindMoney:
		return strconv.FormatInt(v.cents, 10)
	case KindNumber:
		return strconv.FormatFloat(v.num, 'f', -1, 64)
	}
	return v.text
}

// String shows the value with its kind, as in generated code: Time("10:00"), Money(2250).
func (v Value) String() string {
	switch v.kind {
	case KindString:
		return fmt.Sprintf("String(%q)", v.text)
	case KindDate:
		return fmt.Sprintf("Date(%q)", v.text)
	case KindTime:
		return fmt.Sprintf("Time(%q)", v.text)
	case KindMoney:
		return fmt.Sprintf("Money(%d)", v.cents)
	}
	return fmt.Sprintf("Number(%s)", strconv.FormatFloat(v.num, 'g', -1, 64))
}

// GoString is String, so %#v shows the same.
func (v Value) GoString() string { return v.String() }

// Keyword is a step's keyword.
type Keyword int

const (
	Given Keyword = iota
	When
	Then
	And
	But
)

// String is the keyword as the spec writes it: "Given", "When", ...
func (k Keyword) String() string {
	switch k {
	case Given:
		return "Given"
	case When:
		return "When"
	case Then:
		return "Then"
	case And:
		return "And"
	case But:
		return "But"
	}
	return fmt.Sprintf("Keyword(%d)", int(k))
}

// StepSpec is one step of an example, as `brine gen go` writes it.
type StepSpec struct {
	Keyword Keyword
	// Text is the step's words as in the spec (for an outline's row, with its cells filled in).
	Text string
	// Values are the step's typed values, in order.
	Values []Value
	// Pattern is the step's words with {} for each slot; a test writes them with a name in each {}.
	Pattern string
	// Slots has one entry per {} in Pattern, in order.
	Slots []SlotSpec
}

// SlotSpec is what a {name} in a test's step text reads.
type SlotSpec struct {
	// Value is the typed value; for a placeholder, its row's cell (typed when the whole cell
	// is one value, else its text).
	Value Value
	// Reads are the indexes in the step's Values that this slot holds: reading the slot reads them.
	Reads []int
}

// RuleSpec is the rule an example belongs to.
type RuleSpec struct {
	ID   string
	Text string
}

// Cell is one typed cell of an outline's row.
type Cell struct {
	Column string
	Value  Value
}

// RowSpec is one row of a Scenario Outline's Examples: table: its ID, its typed cells (by
// column, without `row`), and the template's steps with the cells filled in.
type RowSpec struct {
	ID     string
	Values []Cell
	Steps  []StepSpec
}

// Get is the cell in column. It panics, naming the columns, if there is none.
func (r *RowSpec) Get(column string) Value {
	for _, c := range r.Values {
		if c.Column == column {
			return c.Value
		}
	}
	cols := make([]string, len(r.Values))
	for i, c := range r.Values {
		cols[i] = c.Column
	}
	panic(failure(fmt.Sprintf("row %s has no column %q (columns: %s)", r.ID, column, strings.Join(cols, ", "))))
}

// Str is a string cell (also a date or time, as written).
func (r *RowSpec) Str(column string) string {
	v := r.Get(column)
	switch v.kind {
	case KindString, KindDate, KindTime:
		return v.text
	}
	panic(failure(fmt.Sprintf("row %s column %q is %s, not text: %s", r.ID, column, v.kind, v)))
}

// Num is a number cell.
func (r *RowSpec) Num(column string) float64 {
	v := r.Get(column)
	if v.kind != KindNumber {
		panic(failure(fmt.Sprintf("row %s column %q is %s, not a number: %s", r.ID, column, v.kind, v)))
	}
	return v.num
}

// Int is a whole-number cell.
func (r *RowSpec) Int(column string) int {
	return whole(r.Num(column), func() string { return fmt.Sprintf("row %s column %q", r.ID, column) })
}

// Money is a money cell, in cents.
func (r *RowSpec) Money(column string) int64 {
	v := r.Get(column)
	if v.kind != KindMoney {
		panic(failure(fmt.Sprintf("row %s column %q is %s, not money: %s", r.ID, column, v.kind, v)))
	}
	return v.cents
}

func whole(n float64, what func() string) int {
	if n != math.Trunc(n) || math.Abs(n) >= 9.0e15 {
		panic(failure(fmt.Sprintf("%s is %s, not a whole number", what(), strconv.FormatFloat(n, 'g', -1, 64))))
	}
	return int(n)
}

// ExampleSpec is one example of a spec, as `brine gen go` writes it.
type ExampleSpec struct {
	ID   string
	Hash string
	// Feature is the feature's Prefix:.
	Feature string
	// Spec is the root-relative path of the .feature file.
	Spec   string
	Rule   RuleSpec
	Title  string
	Layers []string
	// Steps are the example's steps; for a Scenario Outline, the template (each row has its own, filled in).
	Steps []StepSpec
	// Rows are a Scenario Outline's rows; nil for a single Example.
	Rows []RowSpec
}

// IsOutline reports whether the example is a Scenario Outline (run it with ScenarioRows).
func (e *ExampleSpec) IsOutline() bool { return e.Rows != nil }

// ParseStepText splits a test's text for a step into its {}-pattern and the names in it.
func ParseStepText(text string) (pattern string, names []string) {
	var b strings.Builder
	rest := text
	for {
		open := strings.IndexByte(rest, '{')
		if open < 0 {
			break
		}
		close := strings.IndexAny(rest[open+1:], "{}")
		if close >= 0 && rest[open+1+close] == '}' {
			b.WriteString(rest[:open])
			b.WriteString("{}")
			names = append(names, rest[open+1:open+1+close])
			rest = rest[open+2+close:]
		} else {
			b.WriteString(rest[:open+1])
			rest = rest[open+1:]
		}
	}
	b.WriteString(rest)
	return b.String(), names
}

func isName(n string) bool {
	if n == "" {
		return false
	}
	for i, c := range n {
		alpha := (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_'
		if !alpha && (i == 0 || c < '0' || c > '9') {
			return false
		}
	}
	return true
}

// checkStepText checks a test's words for a step against the spec's, and returns the slot
// names: the test must name every slot, once each, and match every other word exactly.
func checkStepText(step *StepSpec, index int, text string) ([]string, error) {
	pattern, names := ParseStepText(text)
	problem := ""
	if pattern != step.Pattern {
		problem = "its words differ from the spec"
	} else {
		for i, n := range names {
			if !isName(n) {
				problem = fmt.Sprintf("{%s} is not a name (letters, digits and _)", n)
				break
			}
			for _, m := range names[:i] {
				if m == n {
					problem = fmt.Sprintf("{%s} is used twice", n)
				}
			}
			if problem != "" {
				break
			}
		}
	}
	if problem == "" {
		return names, nil
	}
	return nil, fmt.Errorf("SpecMismatch: step %d is %q, but the test's text for it, %q, doesn't match: %s.\n"+
		"The test's text is the spec's step with a {name} for each value:\n  %q\n"+
		"If the spec changed, review this step's code against its new words before updating them.",
		index+1, step.Keyword.String()+" "+step.Text, text, problem, strings.ReplaceAll(step.Pattern, "{}", "{?}"))
}
