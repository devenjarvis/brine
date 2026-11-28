package brinetest

import (
	"fmt"
	"reflect"
	"strings"
)

// failure is a panic the SDK raises on purpose (a failed assertion, a value of the wrong
// kind): its message is the step's error, without a stack trace.
type failure string

// Step is what each step function gets: the step's typed values, and the assertions that
// count. An outcome step (a Then, and every And/But after it) must make at least one,
// through its Step.
type Step struct {
	spec       *StepSpec
	names      []string
	assertions int
	read       []bool
}

func newStep(spec *StepSpec, names []string) *Step {
	return &Step{spec: spec, names: names, read: make([]bool, len(spec.Values))}
}

func (s *Step) readIndices() []int {
	out := []int{}
	for i, r := range s.read {
		if r {
			out = append(out, i)
		}
	}
	return out
}

func (s *Step) label() string { return s.spec.Keyword.String() + " " + s.spec.Text }

// Spec is the step as generated from the spec.
func (s *Step) Spec() *StepSpec { return s.spec }

// Text is the step's words, as in the spec (row cells filled in).
func (s *Step) Text() string { return s.spec.Text }

// Values is every typed value, in order. Calling it counts as reading all of them.
func (s *Step) Values() []Value {
	for i := range s.read {
		s.read[i] = true
	}
	return append([]Value(nil), s.spec.Values...)
}

func keyName(key any) string {
	switch k := key.(type) {
	case string:
		return "{" + k + "}"
	case int:
		return fmt.Sprintf("value %d", k)
	}
	return fmt.Sprint(key)
}

// Value is a value, whatever its kind: by its {name} in the test's text (a string), or by
// its index from 0 (an int). A name reads every typed value in its slot (a table cell like
// `09:00, 10:00` holds two).
func (s *Step) Value(key any) Value {
	switch k := key.(type) {
	case int:
		if k < 0 || k >= len(s.spec.Values) {
			panic(failure(fmt.Sprintf("%q has %d value(s), so there is no value %d: %v", s.label(), len(s.spec.Values), k, s.spec.Values)))
		}
		s.read[k] = true
		return s.spec.Values[k]
	case string:
		for i, n := range s.names {
			if n == k {
				slot := s.spec.Slots[i]
				for _, r := range slot.Reads {
					s.read[r] = true
				}
				return slot.Value
			}
		}
		named := "nothing"
		if len(s.names) > 0 {
			parts := make([]string, len(s.names))
			for i, n := range s.names {
				parts[i] = "{" + n + "}"
			}
			named = strings.Join(parts, ", ")
		}
		panic(failure(fmt.Sprintf("the test's text for %q has no {%s} (it names: %s)", s.label(), k, named)))
	}
	panic(failure(fmt.Sprintf("a value's key is its {name} (a string) or its index (an int), not %T", key)))
}

func (s *Step) wrong(key any, want string, v Value) {
	panic(failure(fmt.Sprintf("%s of %q is %s, not %s: %s", keyName(key), s.label(), v.kind, want, v)))
}

// Str is a "quoted" string value. In an outline, a placeholder whose cell is a bare word
// (`hidden`) reads as a string too.
func (s *Step) Str(key any) string {
	v := s.Value(key)
	if v.kind != KindString {
		s.wrong(key, "a string", v)
	}
	return v.text
}

// Num is a number value.
func (s *Step) Num(key any) float64 {
	v := s.Value(key)
	if v.kind != KindNumber {
		s.wrong(key, "a number", v)
	}
	return v.num
}

// Int is a whole-number value.
func (s *Step) Int(key any) int {
	n := s.Num(key)
	return whole(n, func() string { return fmt.Sprintf("%s of %q", keyName(key), s.label()) })
}

// Money is a money value, in integer cents ($22.50 is 2250).
func (s *Step) Money(key any) int64 {
	v := s.Value(key)
	if v.kind != KindMoney {
		s.wrong(key, "money", v)
	}
	return v.cents
}

// Date is a date value, as written (2026-03-02).
func (s *Step) Date(key any) string {
	v := s.Value(key)
	if v.kind != KindDate {
		s.wrong(key, "a date", v)
	}
	return v.text
}

// Time is a time value, as written (15:30).
func (s *Step) Time(key any) string {
	v := s.Value(key)
	if v.kind != KindTime {
		s.wrong(key, "a time", v)
	}
	return v.text
}

func (s *Step) fail(format string, args ...any) {
	panic(failure(fmt.Sprintf(format, args...)))
}

// Equal fails the step unless got equals want. Numbers compare by value whatever their Go
// types (an int64 count equals s.Int's int), and so do strings and bools of named types
// (a `type Status string` equals s.Str's string); anything else compares with reflect.DeepEqual.
func (s *Step) Equal(got, want any) {
	s.assertions++
	if !equal(got, want) {
		s.fail("assertion `got == want` failed\n   got: %#v\n  want: %#v", got, want)
	}
}

// NotEqual fails the step if got equals want (as Equal compares).
func (s *Step) NotEqual(got, want any) {
	s.assertions++
	if equal(got, want) {
		s.fail("assertion `got != want` failed\n   got: %#v\n  want: %#v", got, want)
	}
}

// Assert fails the step unless cond holds; what says what was expected.
func (s *Step) Assert(cond bool, what string) {
	s.assertions++
	if !cond {
		s.fail("assertion failed: %s", what)
	}
}

// Contains fails the step unless text contains needle.
func (s *Step) Contains(text, needle string) {
	s.assertions++
	if !strings.Contains(text, needle) {
		s.fail("assertion failed: text does not contain %q\n  text: %q", needle, text)
	}
}

// NoError fails the step if err is not nil.
func (s *Step) NoError(err error) {
	s.assertions++
	if err != nil {
		s.fail("unexpected error: %v", err)
	}
}

func equal(a, b any) bool {
	if reflect.DeepEqual(a, b) {
		return true
	}
	va, vb := reflect.ValueOf(a), reflect.ValueOf(b)
	if !va.IsValid() || !vb.IsValid() {
		return isNil(va) && isNil(vb)
	}
	switch {
	case isNumber(va.Kind()) && isNumber(vb.Kind()):
		return numbersEqual(va, vb)
	case va.Kind() == reflect.String && vb.Kind() == reflect.String:
		return va.String() == vb.String()
	case va.Kind() == reflect.Bool && vb.Kind() == reflect.Bool:
		return va.Bool() == vb.Bool()
	}
	return false
}

// isNil: an untyped nil, or a nil pointer, map, slice, func, chan or interface.
func isNil(v reflect.Value) bool {
	if !v.IsValid() {
		return true
	}
	switch v.Kind() {
	case reflect.Pointer, reflect.Map, reflect.Slice, reflect.Func, reflect.Chan, reflect.Interface:
		return v.IsNil()
	}
	return false
}

func isNumber(k reflect.Kind) bool {
	return isInt(k) || isUint(k) || k == reflect.Float32 || k == reflect.Float64
}

func isInt(k reflect.Kind) bool { return k >= reflect.Int && k <= reflect.Int64 }

func isUint(k reflect.Kind) bool { return k >= reflect.Uint && k <= reflect.Uintptr }

func numbersEqual(a, b reflect.Value) bool {
	ka, kb := a.Kind(), b.Kind()
	switch {
	case isInt(ka) && isInt(kb):
		return a.Int() == b.Int()
	case isUint(ka) && isUint(kb):
		return a.Uint() == b.Uint()
	case isInt(ka) && isUint(kb):
		return a.Int() >= 0 && uint64(a.Int()) == b.Uint()
	case isUint(ka) && isInt(kb):
		return b.Int() >= 0 && uint64(b.Int()) == a.Uint()
	}
	return toFloat(a) == toFloat(b)
}

func toFloat(v reflect.Value) float64 {
	switch {
	case isInt(v.Kind()):
		return float64(v.Int())
	case isUint(v.Kind()):
		return float64(v.Uint())
	}
	return v.Float()
}
