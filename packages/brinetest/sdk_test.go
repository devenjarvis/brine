// The SDK against the conformance goldens: the Go file `brine gen go` writes for each
// spec that passes lint compiles against this package (internal/golden holds copies that
// the conformance test keeps current), and scenarios built on them behave as documented.
package brinetest_test

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"runtime"
	"sort"
	"strings"
	"sync"
	"testing"

	"github.com/devenjarvis/brine/packages/brinetest"
	"github.com/devenjarvis/brine/packages/brinetest/internal/golden/booking"
	"github.com/devenjarvis/brine/packages/brinetest/internal/golden/fmtids"
)

// PICK-SEAT-001's steps, as a test writes them.
const (
	given = "the {time} slot tomorrow has {seats} seats and {active} active booking"
	when  = "a parent books the {time} slot tomorrow"
	then  = "the booking is pending"
	and   = "the {time} slot tomorrow has {left} seats left"
)

// PICK-LEAD-001's.
const (
	leadGiven = "pickup hours on Mondays from {open} to {close} with {minutes}-minute slots"
	leadAnd1  = "a lead time of {hours} hours"
	leadAnd2  = "troop time now is {now} on {date}"
	leadWhen  = "the slots for {date} are listed"
	leadThen  = "the {slot} slot is {bookable}"
)

const thisFile = "packages/brinetest/sdk_test.go"

func noop(*brinetest.Step) {}

func ok(s *brinetest.Step) { s.Assert(true, "x") }

type slot struct {
	seats, active int64
	status        string
}

func seatSteps() *brinetest.Steps {
	var w slot
	return brinetest.NewSteps().
		Given(given, func(s *brinetest.Step) {
			w.seats = int64(s.Int("seats"))
			w.active = int64(s.Int("active"))
		}).
		When(when, func(*brinetest.Step) {
			w.status = "refused"
			if w.active < w.seats {
				w.status = "pending"
			}
			w.active++
		}).
		Then(then, func(s *brinetest.Step) { s.Equal(w.status, "pending") }).
		And(and, func(s *brinetest.Step) { s.Equal(w.seats-w.active, s.Int("left")) })
}

// A runner that writes no results, whatever BRINE_RESULTS_DIR says.
var runner = brinetest.Runner{}

func must(t *testing.T, cond bool, format string, args ...any) {
	t.Helper()
	if !cond {
		t.Fatalf(format, args...)
	}
}

func TestEveryGoldenCompilesAndListsItsExamples(t *testing.T) {
	must(t, len(booking.PICK_EXAMPLES) == 15, "%d", len(booking.PICK_EXAMPLES))
	var ids []string
	for _, e := range fmtids.SHOP_EXAMPLES {
		ids = append(ids, e.ID)
	}
	must(t, reflect.DeepEqual(ids, []string{"SHOP-TOTAL-007", "SHOP-008", "SHOP-009"}), "%v", ids)
	want := []brinetest.Value{brinetest.Time("10:00"), brinetest.Number(2), brinetest.Number(1)}
	must(t, reflect.DeepEqual(booking.PICK_SEAT_001.Steps[0].Values, want), "%v", booking.PICK_SEAT_001.Steps[0].Values)
	must(t, booking.PICK_LEAD_001.Rows[3].Get("now") == brinetest.Time("16:01"), "%v", booking.PICK_LEAD_001.Rows[3].Get("now"))
	must(t, !booking.PICK_SEAT_001.IsOutline() && booking.PICK_LEAD_001.IsOutline(), "IsOutline")
}

func TestAPassingScenario(t *testing.T) {
	r := runner.Run(booking.PICK_SEAT_001, "6a8a", seatSteps())
	must(t, r.Outcome == brinetest.Passed && r.Message == "", "%+v", r)
	must(t, len(r.Steps) == 4, "%+v", r)
}

func TestAStalePinFailsAndKeepsThePinInTheName(t *testing.T) {
	r := runner.Run(booking.PICK_SEAT_001, "0000", seatSteps())
	must(t, r.Name == "PICK-SEAT-001@0000: Booking the last seat", "%q", r.Name)
	must(t, strings.HasPrefix(r.Message, "SpecMismatch") && strings.Contains(r.Message, "pinned 0000, current 6a8a"), "%s", r.Message)
	must(t, len(r.Steps) == 0, "%+v", r.Steps)
}

func TestStepsMustMatchTheSpecInOrder(t *testing.T) {
	wrong := brinetest.NewSteps().Given(given, noop).Then(then, noop)
	r := runner.Run(booking.PICK_SEAT_001, "6a8a", wrong)
	must(t, strings.Contains(r.Message, `step 2 is "When a parent books the 10:00 slot tomorrow", so it needs .When(), not .Then()`), "%s", r.Message)

	short := brinetest.NewSteps().Given(given, noop).When(when, noop)
	r = runner.Run(booking.PICK_SEAT_001, "6a8a", short)
	must(t, strings.Contains(r.Message, "2 step(s) have no code yet") && strings.Contains(r.Message, "And the 10:00 slot tomorrow has 0 seats left"), "%s", r.Message)

	long := seatSteps().And(and, ok)
	r = runner.Run(booking.PICK_SEAT_001, "6a8a", long)
	must(t, strings.Contains(r.Message, ".And() has no matching step"), "%s", r.Message)

	r = runner.Run(booking.PICK_SEAT_001, "6a8a", nil)
	must(t, strings.Contains(r.Message, "4 step(s) have no code yet"), "%s", r.Message)
}

func TestAnOutcomeStepMustAssert(t *testing.T) {
	lazy := brinetest.NewSteps().Given(given, noop).When(when, noop).Then(then, noop).And(and, ok)
	r := runner.Run(booking.PICK_SEAT_001, "6a8a", lazy)
	e := r.Message
	must(t, strings.HasPrefix(e, "THEN the booking is pending\n"), "%s", e)
	must(t, strings.Contains(e, "made no assertion"), "%s", e)
	must(t, strings.Contains(e, "  ok   WHEN a parent books") && strings.Contains(e, "  FAIL THEN the booking is pending"), "%s", e)
}

func TestAFailingAssertionNamesItsStep(t *testing.T) {
	steps := brinetest.NewSteps().
		Given(given, func(s *brinetest.Step) { s.Int(1) }).
		When(when, noop).
		Then(then, func(s *brinetest.Step) { s.Equal("refused", "pending") }).
		And(and, ok)
	r := runner.Run(booking.PICK_SEAT_001, "6a8a", steps)
	must(t, strings.HasPrefix(r.Message, "THEN the booking is pending\nassertion `got == want` failed\n   got: \"refused\"\n  want: \"pending\""), "%s", r.Message)
	// No stack trace for the SDK's own failures.
	must(t, !strings.Contains(r.Message, "goroutine"), "%s", r.Message)
}

func TestAPanicInAStepFailsItWithAStack(t *testing.T) {
	steps := brinetest.NewSteps().
		Given(given, func(*brinetest.Step) {
			var m map[string]int
			m["x"] = 1
		}).
		When(when, noop).Then(then, ok).And(and, ok)
	r := runner.Run(booking.PICK_SEAT_001, "6a8a", steps)
	must(t, strings.HasPrefix(r.Message, "GIVEN the 10:00 slot tomorrow has 2 seats and 1 active booking\npanic: assignment to entry in nil map"), "%s", r.Message)
	must(t, strings.Contains(r.Message, "sdk_test.go"), "%s", r.Message)
	must(t, len(r.Steps) == 1 && !r.Steps[0].Passed, "%+v", r.Steps)
}

type facts struct {
	index      int
	outcome    bool
	assertions int
	values     int
	read       []int
}

func TestStepFactsRecordAssertionsAndValuesRead(t *testing.T) {
	// The And step's 0 is never read: the test hardcodes it. That is a fact for the gate
	// (require_values_read), not a test failure.
	var seats, active int
	hardcoded := brinetest.NewSteps().
		Given(given, func(s *brinetest.Step) { seats, active = s.Int(1), s.Int(2) }).
		When(when, func(*brinetest.Step) { active++ }).
		Then(then, func(s *brinetest.Step) { s.Assert(true, "pending") }).
		And(and, func(s *brinetest.Step) {
			s.Equal(seats-active, 0)
			s.Assert(true, "twice")
		})
	r := runner.Run(booking.PICK_SEAT_001, "6a8a", hardcoded)
	must(t, r.Outcome == brinetest.Passed, "%+v", r)
	var got []facts
	for _, s := range r.Steps {
		got = append(got, facts{s.Index, s.OutcomeStep, s.Assertions, s.Values, s.ValuesRead})
		must(t, s.Passed, "%+v", s)
	}
	want := []facts{{0, false, 0, 3, []int{1, 2}}, {1, false, 0, 1, []int{}}, {2, true, 1, 0, []int{}}, {3, true, 2, 2, []int{}}}
	must(t, reflect.DeepEqual(got, want), "%+v", got)
	must(t, reflect.DeepEqual(r.Unread(), [][2]int{{3, 0}, {3, 1}}), "%v", r.Unread())

	// Reading them all leaves nothing unread; s.Values() reads every value.
	honest := brinetest.NewSteps().
		Given(given, func(s *brinetest.Step) { seats, active = s.Int(1), s.Int(2) }).
		When(when, func(*brinetest.Step) { active++ }).
		Then(then, ok).
		And(and, func(s *brinetest.Step) {
			_ = s.Time(0)
			s.Equal(seats-active, s.Int(1))
		})
	r = runner.Run(booking.PICK_SEAT_001, "6a8a", honest)
	must(t, r.Outcome == brinetest.Passed && len(r.Unread()) == 0, "%+v", r)
	all := brinetest.NewSteps().Given(given, noop).When(when, noop).Then(then, ok).
		And(and, func(s *brinetest.Step) { s.Assert(len(s.Values()) == 2, "two values") })
	r = runner.Run(booking.PICK_SEAT_001, "6a8a", all)
	must(t, r.Outcome == brinetest.Passed && len(r.Unread()) == 0, "%+v", r)

	// A failing step is the last one reported.
	failing := brinetest.NewSteps().Given(given, noop).When(when, func(*brinetest.Step) { panic("boom") }).Then(then, noop).And(and, noop)
	r = runner.Run(booking.PICK_SEAT_001, "6a8a", failing)
	must(t, len(r.Steps) == 2 && r.Steps[0].Passed && !r.Steps[1].Passed, "%+v", r.Steps)
}

func TestWrongValueTypesSayWhatTheyAre(t *testing.T) {
	steps := brinetest.NewSteps().Given(given, func(s *brinetest.Step) { s.Str(0) }).When(when, noop).Then(then, ok).And(and, ok)
	r := runner.Run(booking.PICK_SEAT_001, "6a8a", steps)
	must(t, strings.Contains(r.Message, `value 0 of "Given the 10:00 slot tomorrow has 2 seats and 1 active booking" is a time, not a string`), "%s", r.Message)

	steps = brinetest.NewSteps().Given(given, func(s *brinetest.Step) { s.Int(3.5) }).When(when, noop).Then(then, ok).And(and, ok)
	r = runner.Run(booking.PICK_SEAT_001, "6a8a", steps)
	must(t, strings.Contains(r.Message, "a value's key is its {name} (a string) or its index (an int), not float64"), "%s", r.Message)
}

func TestEqualComparesNumbersStringsAndBoolsByValue(t *testing.T) {
	type status string
	type count int32
	cases := []struct {
		got, want any
		equal     bool
	}{
		{int64(2), 2, true},
		{count(2), 2, true},
		{uint8(2), 2, true},
		{2.0, 2, true},
		{2.5, 2, false},
		{-1, uint(1), false},
		{status("pending"), "pending", true},
		{status("pending"), "refused", false},
		{[]int{1, 2}, []int{1, 2}, true},
		{nil, (*slot)(nil), true},
		{nil, 0, false},
		{"2", 2, false},
	}
	for _, c := range cases {
		var got bool
		steps := brinetest.NewSteps().Given(given, noop).When(when, noop).
			Then(then, func(s *brinetest.Step) { s.Equal(c.got, c.want) }).And(and, ok)
		got = runner.Run(booking.PICK_SEAT_001, "6a8a", steps).Outcome == brinetest.Passed
		must(t, got == c.equal, "Equal(%#v, %#v) passed=%v", c.got, c.want, got)
		steps = brinetest.NewSteps().Given(given, noop).When(when, noop).
			Then(then, func(s *brinetest.Step) { s.NotEqual(c.got, c.want) }).And(and, ok)
		got = runner.Run(booking.PICK_SEAT_001, "6a8a", steps).Outcome == brinetest.Passed
		must(t, got != c.equal, "NotEqual(%#v, %#v) passed=%v", c.got, c.want, got)
	}
}

func TestContainsAndNoError(t *testing.T) {
	steps := brinetest.NewSteps().Given(given, noop).When(when, noop).
		Then(then, func(s *brinetest.Step) { s.Contains("That time just filled up.", "filled") }).
		And(and, func(s *brinetest.Step) { s.NoError(fmt.Errorf("seat taken")) })
	r := runner.Run(booking.PICK_SEAT_001, "6a8a", steps)
	must(t, r.Steps[2].Passed && r.Steps[2].Assertions == 1, "%+v", r.Steps)
	must(t, strings.Contains(r.Message, "unexpected error: seat taken"), "%s", r.Message)
}

func leadSteps(row *brinetest.RowSpec) *brinetest.Steps {
	return brinetest.NewSteps().Given(leadGiven, noop).And(leadAnd1, noop).And(leadAnd2, noop).When(leadWhen, noop).
		Then(leadThen, func(s *brinetest.Step) {
			want := row.Str("bookable")
			if row.ID == "b" {
				want = "nope"
			}
			s.Equal(row.Str("bookable"), want)
		})
}

func TestRowsRunEveryRowAndNameEachCase(t *testing.T) {
	rs := runner.RunRows(booking.PICK_LEAD_001, "07b5", leadSteps)
	var names []string
	var failed []bool
	for _, r := range rs {
		names = append(names, r.Name)
		failed = append(failed, r.Outcome == brinetest.Failed)
	}
	must(t, reflect.DeepEqual(names, []string{
		"PICK-LEAD-001a@07b5: A 2-hour lead time on Monday 2026-03-02 (row a)",
		"PICK-LEAD-001b@07b5: A 2-hour lead time on Monday 2026-03-02 (row b)",
		"PICK-LEAD-001c@07b5: A 2-hour lead time on Monday 2026-03-02 (row c)",
		"PICK-LEAD-001d@07b5: A 2-hour lead time on Monday 2026-03-02 (row d)",
	}), "%q", names)
	must(t, reflect.DeepEqual(failed, []bool{false, true, false, false}), "%v", failed)

	// A row whose steps panic while being built fails on its own.
	rs = runner.RunRows(booking.PICK_LEAD_001, "07b5", func(row *brinetest.RowSpec) *brinetest.Steps {
		if row.ID == "c" {
			row.Int("nope")
		}
		return leadSteps(row)
	})
	must(t, strings.Contains(rs[2].Message, `building the steps for row c panicked: row c has no column "nope" (columns: now, slot, bookable)`), "%s", rs[2].Message)
}

func TestSingleAndTableExamplesNeedTheRightFunction(t *testing.T) {
	r := runner.Run(booking.PICK_LEAD_001, "07b5", brinetest.NewSteps())
	must(t, strings.Contains(r.Message, "use ScenarioRows"), "%s", r.Message)
	rs := runner.RunRows(booking.PICK_SEAT_002, "f47e", func(*brinetest.RowSpec) *brinetest.Steps { return brinetest.NewSteps() })
	must(t, len(rs) == 1 && strings.Contains(rs[0].Message, "use Scenario"), "%+v", rs)
}

func TestStepTextMustMatchTheSpec(t *testing.T) {
	run := func(text string) string {
		return runner.Run(booking.PICK_SEAT_001, "6a8a", brinetest.NewSteps().Given(text, noop)).Message
	}
	e := run("the {time} slot today has {seats} seats and {active} active booking")
	must(t, strings.HasPrefix(e, `SpecMismatch: step 1 is "Given the 10:00 slot tomorrow has 2 seats and 1 active booking"`), "%s", e)
	must(t, strings.Contains(e, "its words differ from the spec"), "%s", e)
	must(t, strings.Contains(e, `"the {?} slot tomorrow has {?} seats and {?} active booking"`), "%s", e)
	// Every value is named: the spec's literal where a value goes does not match.
	must(t, strings.Contains(run("the 10:00 slot tomorrow has 2 seats and 1 active booking"), "words differ"), "literal")
	must(t, strings.Contains(run("the {t} slot tomorrow has {t} seats and {active} active booking"), "{t} is used twice"), "twice")
	must(t, strings.Contains(run("the {a b} slot tomorrow has {seats} seats and {active} active booking"), "{a b} is not a name"), "name")
	must(t, strings.Contains(run("the {1x} slot tomorrow has {seats} seats and {active} active booking"), "{1x} is not a name"), "digit")
}

func TestParseStepText(t *testing.T) {
	p, n := brinetest.ParseStepText("a {x} and { {y} }")
	must(t, p == "a {} and { {} }" && reflect.DeepEqual(n, []string{"x", "y"}), "%q %q", p, n)
}

func TestValuesByNameReadTheirSlot(t *testing.T) {
	var gotTime string
	var gotSeats int
	steps := brinetest.NewSteps().
		Given(given, func(s *brinetest.Step) { gotTime, gotSeats = s.Time("time"), s.Int("seats") }).
		When(when, noop).Then(then, ok).
		And(and, func(s *brinetest.Step) { s.Equal(s.Int("left"), 0) })
	r := runner.Run(booking.PICK_SEAT_001, "6a8a", steps)
	must(t, r.Outcome == brinetest.Passed && gotTime == "10:00" && gotSeats == 2, "%+v", r)
	var read [][]int
	for _, s := range r.Steps {
		read = append(read, s.ValuesRead)
	}
	must(t, reflect.DeepEqual(read, [][]int{{0, 1}, {}, {}, {1}}), "%v", read)

	unknown := brinetest.NewSteps().Given(given, func(s *brinetest.Step) { s.Int("boxes") }).When(when, noop).Then(then, ok).And(and, ok)
	e := runner.Run(booking.PICK_SEAT_001, "6a8a", unknown).Message
	must(t, strings.Contains(e, "has no {boxes} (it names: {time}, {seats}, {active})"), "%s", e)
}

func TestAnOutlinePlaceholderIsASlotHoldingTheRowsCell(t *testing.T) {
	rs := runner.RunRows(booking.PICK_LEAD_001, "07b5", func(row *brinetest.RowSpec) *brinetest.Steps {
		return brinetest.NewSteps().
			Given(leadGiven, func(s *brinetest.Step) { s.Equal(s.Int("minutes"), 60) }).
			And(leadAnd1, noop).
			And(leadAnd2, func(s *brinetest.Step) {
				if s.Time("now") != row.Str("now") {
					panic("now")
				}
			}).
			When(leadWhen, noop).
			// `bookable` is a bare word, not a typed value: it reads as text and holds no values.
			Then(leadThen, func(s *brinetest.Step) { s.Equal(s.Str("bookable"), row.Str("bookable")) })
	})
	for _, r := range rs {
		must(t, r.Outcome == brinetest.Passed, "%+v", r)
	}
	must(t, len(rs[0].Steps[4].ValuesRead) == 0, "%v", rs[0].Steps[4].ValuesRead)
	must(t, reflect.DeepEqual(rs[0].Steps[2].ValuesRead, []int{0}), "%v", rs[0].Steps[2].ValuesRead)
}

func TestRowAccessors(t *testing.T) {
	row := &fmtids.SHOP_009.Rows[1]
	must(t, row.Int("n") == 10 && row.Num("n") == 10 && row.Money("total") == 6000, "%+v", row)
	must(t, brinetest.Money(6000).Text() == "6000" && brinetest.Number(2.5).Text() == "2.5", "Text")
	must(t, fmt.Sprint(brinetest.Time("10:00")) == `Time("10:00")`, "%v", brinetest.Time("10:00"))
}

func listResults(t *testing.T, dir string) []string {
	t.Helper()
	entries, err := os.ReadDir(dir)
	if err != nil {
		t.Fatal(err)
	}
	var names []string
	for _, e := range entries {
		names = append(names, e.Name())
	}
	sort.Strings(names)
	return names
}

func read(t *testing.T, path string) string {
	t.Helper()
	b, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

func TestRecordsCarryTheCaseTheTestFileAndStepFacts(t *testing.T) {
	dir := t.TempDir()
	pid := os.Getpid()
	r := brinetest.Runner{ResultsDir: dir, RunID: "run-1"}
	// A record already there under this process's name (a process that exited, whose ID was reused) is kept.
	taken := fmt.Sprintf("packages_brinetest_sdk_test_go--PICK-SEAT-002--%d.jsonl", pid)
	if err := os.WriteFile(filepath.Join(dir, taken), []byte("earlier\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	r.Run(booking.PICK_SEAT_001, "6a8a", seatSteps())
	r.Run(booking.PICK_SEAT_002, "f47e", brinetest.NewSteps())
	// A second test claiming the same case in the same file gets its own file.
	r.Run(booking.PICK_SEAT_001, "6a8a", seatSteps())
	files := listResults(t, dir)
	want := []string{
		fmt.Sprintf("packages_brinetest_sdk_test_go--PICK-SEAT-001--%d.jsonl", pid),
		fmt.Sprintf("packages_brinetest_sdk_test_go--PICK-SEAT-001--%d~2.jsonl", pid),
		fmt.Sprintf("packages_brinetest_sdk_test_go--PICK-SEAT-002--%d.2.jsonl", pid),
		taken,
	}
	must(t, reflect.DeepEqual(files, want), "%q", files)
	must(t, read(t, filepath.Join(dir, taken)) == "earlier\n", "overwrote a record")

	pass := read(t, filepath.Join(dir, files[0]))
	must(t, strings.Count(pass, "\n") == 1 && strings.HasSuffix(pass, "\n"), "%s", pass)
	must(t, strings.HasPrefix(pass, `{"version":1,"run":"run-1","sdk":"brinetest `), "%s", pass)
	must(t, strings.Contains(pass, `"case":"PICK-SEAT-001","example":"PICK-SEAT-001","row":null,"pin":"6a8a","title":"Booking the last seat","file":"`+thisFile+`","outcome":"passed","message":""`), "%s", pass)
	must(t, strings.Contains(pass, `{"index":3,"keyword":"And","outcome":"passed","outcome_step":true,"assertions":1,"values":2,"values_read":[1]}`), "%s", pass)
	fail := read(t, filepath.Join(dir, files[2]))
	must(t, strings.Contains(fail, `"outcome":"failed","message":"SpecMismatch: 3 step(s) have no code yet:\n  Given the 10:00`), "%s", fail)
	must(t, strings.Contains(fail, `"steps":[]`), "%s", fail)

	// The gate's fields, no more and no fewer.
	var rec map[string]any
	if err := json.Unmarshal([]byte(pass), &rec); err != nil {
		t.Fatal(err)
	}
	var keys []string
	for k := range rec {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	must(t, reflect.DeepEqual(keys, []string{"at", "case", "example", "file", "message", "outcome", "pin", "row", "run", "sdk", "steps", "title", "version"}), "%v", keys)
}

func TestRowsReportTheCallersFileToo(t *testing.T) {
	dir := t.TempDir()
	r := brinetest.Runner{ResultsDir: dir}
	r.RunRows(booking.PICK_LEAD_001, "07b5", func(*brinetest.RowSpec) *brinetest.Steps { return brinetest.NewSteps() })
	files := listResults(t, dir)
	must(t, len(files) == 4, "%q", files)
	for i, f := range files {
		text := read(t, filepath.Join(dir, f))
		must(t, strings.Contains(text, `"run":null`) && strings.Contains(text, `"file":"`+thisFile+`"`), "%s", text)
		must(t, strings.Contains(text, fmt.Sprintf(`"case":"PICK-LEAD-001%c","example":"PICK-LEAD-001","row":"%c"`, 'a'+i, 'a'+i)), "%s", text)
	}
}

// fakeT stands in for the *testing.T a Scenario runs in, so a failing Scenario can be
// watched without failing this test. Its FailNow and SkipNow stop the goroutine, as
// testing's do.
type fakeT struct {
	testing.TB
	mu      sync.Mutex
	failed  bool
	skipped bool
	logs    []string
}

func (f *fakeT) Helper() {}
func (f *fakeT) Failed() bool {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.failed
}
func (f *fakeT) Skipped() bool {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.skipped
}
func (f *fakeT) Errorf(format string, args ...any) {
	f.mu.Lock()
	f.failed = true
	f.logs = append(f.logs, fmt.Sprintf(format, args...))
	f.mu.Unlock()
}
func (f *fakeT) FailNow() {
	f.mu.Lock()
	f.failed = true
	f.mu.Unlock()
	runtime.Goexit()
}
func (f *fakeT) Fatalf(format string, args ...any) {
	f.Errorf(format, args...)
	f.FailNow()
}
func (f *fakeT) SkipNow() {
	f.mu.Lock()
	f.skipped = true
	f.mu.Unlock()
	runtime.Goexit()
}

// inFakeT runs body as a test of its own, in its own goroutine, and returns that test.
func inFakeT(body func(t *fakeT)) *fakeT {
	f := &fakeT{}
	done := make(chan struct{})
	go func() {
		defer close(done)
		body(f)
	}()
	<-done
	return f
}

// oneRecord reads the only record in dir.
func oneRecord(t *testing.T, dir string) map[string]any {
	t.Helper()
	files := listResults(t, dir)
	must(t, len(files) == 1, "%q", files)
	var rec map[string]any
	if err := json.Unmarshal([]byte(read(t, filepath.Join(dir, files[0]))), &rec); err != nil {
		t.Fatal(err)
	}
	return rec
}

func TestScenarioReportsThroughTheEnvironmentAndFailsItsTest(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("BRINE_RESULTS_DIR", dir)
	t.Setenv("BRINE_RUN_ID", "run-2")
	f := inFakeT(func(ft *fakeT) { brinetest.Scenario(ft, booking.PICK_SEAT_001, "6a8a", seatSteps()) })
	must(t, !f.Failed(), "%v", f.logs)
	rec := oneRecord(t, dir)
	must(t, rec["outcome"] == "passed" && rec["run"] == "run-2" && rec["file"] == thisFile, "%v", rec)

	dir = t.TempDir()
	t.Setenv("BRINE_RESULTS_DIR", dir)
	f = inFakeT(func(ft *fakeT) { brinetest.Scenario(ft, booking.PICK_SEAT_001, "0000", seatSteps()) })
	must(t, f.Failed() && len(f.logs) == 1 && strings.HasPrefix(f.logs[0], "PICK-SEAT-001@0000: Booking the last seat\nSpecMismatch"), "%v", f.logs)
	must(t, oneRecord(t, dir)["outcome"] == "failed", "record")
}

func TestScenarioRowsFailsWithEveryFailingRow(t *testing.T) {
	t.Setenv("BRINE_RESULTS_DIR", t.TempDir())
	f := inFakeT(func(ft *fakeT) {
		brinetest.ScenarioRows(ft, booking.PICK_LEAD_001, "07b5", func(*brinetest.RowSpec) *brinetest.Steps {
			return brinetest.NewSteps().Given(leadGiven, noop).And(leadAnd1, noop).And(leadAnd2, noop).When(leadWhen, noop).Then(leadThen, noop)
		})
	})
	must(t, f.Failed() && len(f.logs) == 1 && strings.HasPrefix(f.logs[0], "4 of 4 row(s) failed"), "%v", f.logs)
}

func TestAStepThatStopsTheTestIsStillReported(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("BRINE_RESULTS_DIR", dir)
	f := inFakeT(func(ft *fakeT) {
		brinetest.Scenario(ft, booking.PICK_SEAT_001, "6a8a", brinetest.NewSteps().
			Given(given, noop).
			When(when, func(*brinetest.Step) { ft.Fatalf("no database") }).
			Then(then, ok).And(and, ok))
	})
	must(t, f.Failed(), "not failed")
	rec := oneRecord(t, dir)
	must(t, rec["outcome"] == "failed", "%v", rec)
	must(t, strings.HasPrefix(rec["message"].(string), "WHEN a parent books the 10:00 slot tomorrow\nthe step stopped the test"), "%v", rec["message"])
	steps := rec["steps"].([]any)
	must(t, len(steps) == 2 && steps[1].(map[string]any)["outcome"] == "failed", "%v", steps)

	dir = t.TempDir()
	t.Setenv("BRINE_RESULTS_DIR", dir)
	inFakeT(func(ft *fakeT) {
		brinetest.Scenario(ft, booking.PICK_SEAT_001, "6a8a", brinetest.NewSteps().
			Given(given, func(*brinetest.Step) { ft.SkipNow() }).
			When(when, noop).Then(then, ok).And(and, ok))
	})
	rec = oneRecord(t, dir)
	must(t, rec["outcome"] == "skipped", "%v", rec)
}

func TestATestMarkedFailedDuringAStepFailsTheStep(t *testing.T) {
	t.Setenv("BRINE_RESULTS_DIR", "")
	f := inFakeT(func(ft *fakeT) {
		brinetest.Scenario(ft, booking.PICK_SEAT_001, "6a8a", brinetest.NewSteps().
			Given(given, noop).
			When(when, func(*brinetest.Step) { ft.Errorf("slow") }).
			Then(then, ok).And(and, ok))
	})
	last := f.logs[len(f.logs)-1]
	must(t, strings.Contains(last, "WHEN a parent books the 10:00 slot tomorrow\nthe test was marked failed during this step"), "%v", f.logs)
}

func TestARelativeResultsDirIsTakenFromTheProjectRoot(t *testing.T) {
	t.Setenv("BRINE_RESULTS_DIR", ".brine/x")
	t.Setenv("BRINE_RUN_ID", "")
	r := brinetest.RunnerFromEnv()
	wd, _ := os.Getwd()
	must(t, r.ResultsDir == filepath.Join(filepath.Dir(filepath.Dir(wd)), ".brine", "x") && r.RunID == "", "%+v", r)
}
