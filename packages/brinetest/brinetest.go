package brinetest

import (
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"runtime/debug"
	"strings"
	"testing"
	"time"
)

// Version is the SDK's version, reported in each record's "sdk" field.
const Version = "0.1.0"

// StepFunc is a step's code. It gets the step: its values, and the assertions that count.
type StepFunc func(s *Step)

type stepFn struct {
	keyword Keyword
	text    string
	f       StepFunc
}

// Steps is a scenario's step functions, in order. Build it with NewSteps and one method per
// spec step. The steps share state through the variables their closures capture.
type Steps struct {
	fns []stepFn
}

// NewSteps starts an empty list of steps.
func NewSteps() *Steps { return &Steps{} }

func (s *Steps) push(k Keyword, text string, f StepFunc) *Steps {
	s.fns = append(s.fns, stepFn{k, text, f})
	return s
}

// Given binds the spec's next step, a Given. text is the step's words with a {name} for
// each value (see the package docs).
func (s *Steps) Given(text string, f StepFunc) *Steps { return s.push(Given, text, f) }

// When binds the spec's next step, a When.
func (s *Steps) When(text string, f StepFunc) *Steps { return s.push(When, text, f) }

// Then binds the spec's next step, a Then.
func (s *Steps) Then(text string, f StepFunc) *Steps { return s.push(Then, text, f) }

// And binds the spec's next step, an And.
func (s *Steps) And(text string, f StepFunc) *Steps { return s.push(And, text, f) }

// But binds the spec's next step, a But.
func (s *Steps) But(text string, f StepFunc) *Steps { return s.push(But, text, f) }

// TestName is the name the gate matches: `PICK-LEAD-001a@edbb: Title (row a)`. pinned is the
// test's pin; row is nil for a single Example.
func TestName(example *ExampleSpec, pinned string, row *RowSpec) string {
	if row != nil {
		return fmt.Sprintf("%s%s@%s: %s (row %s)", example.ID, row.ID, pinned, example.Title, row.ID)
	}
	return fmt.Sprintf("%s@%s: %s", example.ID, pinned, example.Title)
}

// StepFacts are the facts about one step that ran, as reported to the gate.
type StepFacts struct {
	Index   int
	Keyword Keyword
	Passed  bool
	// OutcomeStep: a Then, or an And/But after the first Then.
	OutcomeStep bool
	// Assertions made through the step's Step.
	Assertions int
	// Values is how many typed values the step has.
	Values int
	// ValuesRead are the indexes of the values an accessor read.
	ValuesRead []int
}

// Outcome of a case.
const (
	Passed  = "passed"
	Failed  = "failed"
	Skipped = "skipped"
)

// CaseResult is the result of one case: the example, or one row of it.
type CaseResult struct {
	Name string
	// Outcome is Passed, Failed or Skipped.
	Outcome string
	// Message is empty when the case passed; else it starts with the failing step's words.
	Message string
	// Steps are the steps that ran, in order (none when the case failed before running any).
	Steps    []StepFacts
	Duration time.Duration
}

// Unread lists [step, value] index pairs of outcome-step values no accessor read.
func (r CaseResult) Unread() [][2]int {
	var out [][2]int
	for _, s := range r.Steps {
		if !s.OutcomeStep {
			continue
		}
		for v := 0; v < s.Values; v++ {
			read := false
			for _, x := range s.ValuesRead {
				read = read || x == v
			}
			if !read {
				out = append(out, [2]int{s.Index, v})
			}
		}
	}
	return out
}

// Runner says how scenarios run and report. Scenario and ScenarioRows use RunnerFromEnv.
type Runner struct {
	// ResultsDir is where each case's record goes (one .jsonl file per case); empty for none.
	ResultsDir string
	// RunID is the run the records belong to (BRINE_RUN_ID, set by `brine run`).
	RunID string
}

// RunnerFromEnv reads BRINE_RESULTS_DIR and BRINE_RUN_ID. A relative results directory is
// taken from the project root: the nearest directory at or above the working directory
// that holds brine.toml (`go test` runs each package's tests in its own directory).
func RunnerFromEnv() Runner {
	dir := os.Getenv("BRINE_RESULTS_DIR")
	if dir != "" && !filepath.IsAbs(dir) {
		dir = filepath.Join(projectRoot(), dir)
	}
	return Runner{ResultsDir: dir, RunID: os.Getenv("BRINE_RUN_ID")}
}

func callerFile() string {
	_, file, _, ok := runtime.Caller(2)
	if !ok {
		return "unknown"
	}
	return file
}

// Scenario runs a single Example as part of the test t, and fails t if the case fails.
// pinned is the spec hash the test was written against (`brine show` and `brine scaffold`
// print it). The case's record names the file Scenario is called from.
func Scenario(t testing.TB, example *ExampleSpec, pinned string, steps *Steps) {
	t.Helper()
	r := RunnerFromEnv().runOne(example, pinned, steps, callerFile(), t)
	if r.Outcome == Failed {
		t.Fatalf("%s\n%s", r.Name, r.Message)
	}
}

// ScenarioRows runs every row of a Scenario Outline as its own case, all in the test t, each
// with the steps rowSteps builds for it. Every row runs; t fails if any row does.
func ScenarioRows(t testing.TB, example *ExampleSpec, pinned string, rowSteps func(row *RowSpec) *Steps) {
	t.Helper()
	results := RunnerFromEnv().runRows(example, pinned, rowSteps, callerFile(), t)
	var failed []string
	for _, r := range results {
		if r.Outcome == Failed {
			failed = append(failed, r.Name+"\n"+r.Message)
		}
	}
	if len(failed) > 0 {
		t.Fatalf("%d of %d row(s) failed\n\n%s", len(failed), len(results), strings.Join(failed, "\n\n"))
	}
}

// Run runs a single Example and returns its result; it does not fail any test. Its record
// names the file Run is called from: a test cannot report for another file.
func (r Runner) Run(example *ExampleSpec, pinned string, steps *Steps) CaseResult {
	return r.runOne(example, pinned, steps, callerFile(), nil)
}

// RunRows runs every row of a Scenario Outline and returns their results. Like Run, the
// records name the file RunRows is called from.
func (r Runner) RunRows(example *ExampleSpec, pinned string, rowSteps func(row *RowSpec) *Steps) []CaseResult {
	return r.runRows(example, pinned, rowSteps, callerFile(), nil)
}

func (r Runner) runOne(example *ExampleSpec, pinned string, steps *Steps, file string, t testing.TB) CaseResult {
	name := TestName(example, pinned, nil)
	if example.IsOutline() {
		res := failed(name, example.ID+" is a Scenario Outline: use ScenarioRows")
		r.report(res, example, pinned, nil, file)
		return res
	}
	return r.runCase(name, example, pinned, nil, example.Steps, steps, file, t)
}

func (r Runner) runRows(example *ExampleSpec, pinned string, rowSteps func(row *RowSpec) *Steps, file string, t testing.TB) []CaseResult {
	if !example.IsOutline() {
		res := failed(TestName(example, pinned, nil), example.ID+" is a single Example: use Scenario")
		r.report(res, example, pinned, nil, file)
		return []CaseResult{res}
	}
	var out []CaseResult
	for i := range example.Rows {
		row := &example.Rows[i]
		name := TestName(example, pinned, row)
		started := time.Now()
		steps, msg := buildRow(rowSteps, row)
		var res CaseResult
		if msg != "" {
			res = failed(name, msg)
			res.Duration = time.Since(started)
			r.report(res, example, pinned, row, file)
		} else {
			res = r.runCase(name, example, pinned, row, row.Steps, steps, file, t)
		}
		out = append(out, res)
	}
	return out
}

func buildRow(rowSteps func(row *RowSpec) *Steps, row *RowSpec) (steps *Steps, msg string) {
	defer func() {
		if p := recover(); p != nil {
			msg = fmt.Sprintf("building the steps for row %s panicked: %s", row.ID, panicMessage(p))
		}
	}()
	return rowSteps(row), ""
}

func failed(name, message string) CaseResult {
	return CaseResult{Name: name, Outcome: Failed, Message: message, Steps: []StepFacts{}}
}

func panicMessage(p any) string {
	if f, ok := p.(failure); ok {
		return string(f)
	}
	return fmt.Sprintf("panic: %v\n\n%s", p, debug.Stack())
}

func methodName(k Keyword) string { return "." + k.String() + "()" }

// bind checks the step functions against the spec's steps, one for one, keyword and words,
// and returns each step's slot names.
func bind(example *ExampleSpec, pinned string, specSteps []StepSpec, steps *Steps) ([][]string, string) {
	if pinned != example.Hash {
		return nil, fmt.Sprintf("SpecMismatch: %s: the spec changed since this test was written (pinned %s, current %s). "+
			"Review the test against the spec (`brine checklist %s`), then re-pin it to %q.",
			example.ID, pinned, example.Hash, example.ID, example.Hash)
	}
	var fns []stepFn
	if steps != nil {
		fns = steps.fns
	}
	names := make([][]string, 0, len(fns))
	for i, f := range fns {
		if i >= len(specSteps) {
			return nil, fmt.Sprintf("SpecMismatch: %s has no matching step: the spec has %d step(s). Regenerate the test from the spec.",
				methodName(f.keyword), len(specSteps))
		}
		s := &specSteps[i]
		if s.Keyword != f.keyword {
			return nil, fmt.Sprintf("SpecMismatch: step %d is %q, so it needs %s, not %s",
				i+1, s.Keyword.String()+" "+s.Text, methodName(s.Keyword), methodName(f.keyword))
		}
		n, err := checkStepText(s, i, f.text)
		if err != nil {
			return nil, err.Error()
		}
		names = append(names, n)
	}
	if len(fns) < len(specSteps) {
		var missing []string
		for _, s := range specSteps[len(fns):] {
			missing = append(missing, "  "+s.Keyword.String()+" "+s.Text)
		}
		return nil, fmt.Sprintf("SpecMismatch: %d step(s) have no code yet:\n%s", len(specSteps)-len(fns), strings.Join(missing, "\n"))
	}
	return names, ""
}

func trail(specSteps []StepSpec, at int) string {
	lines := make([]string, len(specSteps))
	for j, s := range specSteps {
		mark := "       "
		if j < at {
			mark = "  ok   "
		} else if j == at {
			mark = "  FAIL "
		}
		lines[j] = mark + strings.ToUpper(s.Keyword.String()) + " " + s.Text
	}
	return strings.Join(lines, "\n")
}

// runCase binds and runs one case and reports it. t, when given, is the test the case runs
// in: a step that marks it failed (t.Error) fails, and one that stops it (t.Fatal, t.Skip,
// runtime.Goexit) is reported as it unwinds.
func (r Runner) runCase(name string, example *ExampleSpec, pinned string, row *RowSpec, specSteps []StepSpec, steps *Steps, file string, t testing.TB) (res CaseResult) {
	started := time.Now()
	names, msg := bind(example, pinned, specSteps, steps)
	if msg != "" {
		res = failed(name, msg)
		res.Duration = time.Since(started)
		r.report(res, example, pinned, row, file)
		return res
	}

	res = CaseResult{Name: name, Outcome: Passed, Steps: []StepFacts{}}
	current := -1
	var step *Step
	finished := false
	// Runs as runtime.Goexit unwinds too (t.FailNow, t.SkipNow from inside a step), so the
	// case is still reported.
	defer func() {
		if finished {
			return
		}
		res.Outcome = Failed
		why := "the step stopped the test (t.FailNow, t.Fatal or runtime.Goexit)"
		if t != nil && t.Skipped() {
			res.Outcome = Skipped
			why = "the step skipped the test (t.Skip)"
		}
		if step != nil {
			spec := &specSteps[current]
			res.Steps = append(res.Steps, facts(current, spec, step, false, outcomeStep(specSteps, current)))
			res.Message = fmt.Sprintf("%s %s\n%s\n\n%s", strings.ToUpper(spec.Keyword.String()), spec.Text, why, trail(specSteps, current))
		} else {
			res.Message = why
		}
		res.Duration = time.Since(started)
		r.report(res, example, pinned, row, file)
	}()

	for i, f := range steps.fns {
		spec := &specSteps[i]
		outcome := outcomeStep(specSteps, i)
		current, step = i, newStep(spec, names[i])
		wasFailed := t != nil && t.Failed()
		err := call(f.f, step)
		if err == "" && t != nil && !wasFailed && t.Failed() {
			err = "the test was marked failed during this step (t.Error or t.Fail): assert through the step " +
				"(s.Equal, s.NotEqual, s.Assert, s.Contains, s.NoError) so the failure is the step's"
		}
		if err == "" && outcome && step.assertions == 0 {
			err = "SpecMismatch: this step made no assertion: an outcome step must assert through its step " +
				"(s.Equal, s.NotEqual, s.Assert, s.Contains, s.NoError)"
		}
		res.Steps = append(res.Steps, facts(i, spec, step, err == "", outcome))
		if err != "" {
			res.Outcome = Failed
			res.Message = fmt.Sprintf("%s %s\n%s\n\n%s", strings.ToUpper(spec.Keyword.String()), spec.Text, err, trail(specSteps, i))
			break
		}
	}
	finished = true
	res.Duration = time.Since(started)
	r.report(res, example, pinned, row, file)
	return res
}

// outcomeStep: a Then, or an And/But after the first Then.
func outcomeStep(specSteps []StepSpec, i int) bool {
	for _, s := range specSteps[:i+1] {
		if s.Keyword == Then {
			return true
		}
	}
	return false
}

func facts(i int, spec *StepSpec, step *Step, passed, outcome bool) StepFacts {
	return StepFacts{
		Index:       i,
		Keyword:     spec.Keyword,
		Passed:      passed,
		OutcomeStep: outcome,
		Assertions:  step.assertions,
		Values:      len(spec.Values),
		ValuesRead:  step.readIndices(),
	}
}

// call runs a step function and returns its failure, or "" if it returned normally.
func call(f StepFunc, s *Step) (msg string) {
	defer func() {
		if p := recover(); p != nil {
			msg = panicMessage(p)
		}
	}()
	if f != nil {
		f(s)
	}
	return ""
}
