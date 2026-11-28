# Brine

Strict behavior specs (rules plus concrete examples) in valid Gherkin, compiled to tests,
and a gate that checks every example is covered by a passing, current test.
Built for agent-first teams: a person agrees on the rules, a tester agent
writes tests from the spec alone, a coder agent makes them pass.

```gherkin
  Rule: R4 A booking reserves its cookies: on-hand inventory drops by each quantity booked, even below zero
    Not: a booking is refused because the troop is short

    @PICK-INV-002 @api
    Example: Booking more than the troop has
      Given the troop has 20 Samoas on hand
      When a parent books 21 Samoas
      Then the booking is "pending"
      And the troop has -1 Samoas on hand
```

```ts
scenario(PICK_INV_002, '85fe', (s) => {
	s.given('the troop has {boxes} Samoas on hand', ({ boxes }) => setOnHand('Samoas', boxes));
	s.when('a parent books {boxes} Samoas', async ({ boxes }) => (res = await book({ samoas: boxes })));
	s.then('the booking is {status}', ({ status }) => expect(res.body.request.status).toBe(status));
	s.and('the troop has {left} Samoas on hand', ({ left }) => expect(onHand('Samoas')).toBe(left));
});
```

Each step in the test carries the spec's own words, with a `{name}` where the
spec has a value, so the test reads like the spec. The SDK checks the words
against the spec and hands each step its values by name.

## Install

The `brine` command:

```bash
cargo install brine-cli          # the crate is brine-cli; the binary is brine
```

or a prebuilt binary (Linux, macOS, Windows) from the
[releases page](https://github.com/devenjarvis/brine/releases), which is what CI
should use (see [Trusting the gate in CI](#trusting-the-gate-in-ci)).

An SDK for the tests, one per language:

```bash
npm install -D brine-test                        # Vitest
cargo add --dev brine-test                       # cargo test (`use brine::...`)
go get github.com/devenjarvis/brine/packages/brine   # go test
```

All of them share one version number. Keep the SDK and the `brine` your CI runs
on the same minor version. Releases are cut as described in
[RELEASING.md](RELEASING.md).

## What's here

Every SDK goes by `brine` in test code: `use brine::...` in Rust (the crate
is `brine-test`), `brine.Scenario(...)` in Go
(`github.com/devenjarvis/brine/packages/brine`), and the npm package
`brine-test` for Vitest.

| Path | What |
| --- | --- |
| `crates/brine-core` | Parser, linter, formatter, resolver, TS and Rust generators, scaffold, seal, gate. A library, so every front end reads specs the same way. |
| `crates/brine-cli` | The `brine` binary. |
| `crates/brine-test` | The Rust SDK: `scenario()` / `scenario_rows()` for `cargo test`, reporting each case to the gate. See [Rust SDK](#rust-sdk). |
| `packages/brine` | The Go SDK: `brine.Scenario()` / `ScenarioRows()` for `go test`, reporting each case to the gate. See [Go SDK](#go-sdk). |
| `packages/vitest` | `brine-test` on npm: `scenario()` / `scenario.rows()` for Vitest, reporting each case to the gate. Outcome steps (`Then`, and `And`/`But` after it) must assert: one that calls no `expect` fails the test. |
| `specs/` | Brine's own specs, tested with the Rust SDK and gated in CI. See [Dogfooding](#dogfooding). |
| `conformance/cases` | Golden inputs and outputs every implementation must match. |
| `conformance/gherkin` | Checks every conformance file with Cucumber's own Gherkin parser. |
| `plugin/` | The `brine` Claude Code plugin: the `/brine:spec` workflow and the tester and coder agents. See [Claude Code plugin](#claude-code-plugin). |

## The format

Specs are `.feature` files in valid Gherkin, so editors, GitHub and Cucumber
tooling all read them. Brine reads the same files strictly:

- `Feature: Title`, then `Prefix: PICK` (the ID prefix), free description
  lines, and an optional `Terms:` block of `name: definition` lines.
- `Rule: Rn statement`, then optional `Always:` (invariants) and `Not:`
  (exclusions) lines, then its examples. Nothing else under a `Rule:`.
- Each example is tagged with its ID and layers (`@PICK-SEAT-001 @api`) and is
  an `Example:` (or `Scenario:`) with `Given/When/Then/And/But` steps, or a
  `Scenario Outline:` with `<placeholders>` and one `Examples:` table whose
  first column is `row` (lowercase IDs: `a`, `b`, ...). Each row is its own
  case (`PICK-LEAD-001a`).
- `Background:` is refused: each example states its own Givens.
- ID tags are written by `brine fmt` (`@<PREFIX>-<NNN>`) and never change.
- Typed values: `"quoted"` strings, `$22.50` money (integer cents in code),
  `2026-03-02` dates, `15:30` times, numbers.
- Strict: lint rejects hedging words outside quotes (`should`, `may`, `TBD`,
  `correctly`...), examples without a `Then`, placeholders without a column,
  unknown layers, rules nobody checks, and two features sharing a `Prefix:`.
  It warns (W002) on an outcome step with no typed value, checked per row
  after placeholder substitution in an outline: `Then the booking is pending`
  lets a test assert anything and pass, while `Then the booking is "pending"`
  shows the gate what is expected. A value-free outcome (`Then the booking is
  refused`) becomes checkable by quoting its key word. With
  `require_typed_outcomes = true` it is an error (E014) instead.
- No `{` or `}` in a step (E015): tests write each step's words with `{name}`
  for its values (see [Step text](#step-text)).

Each example has a 4-character hash over its own text and its rule's text,
including the rule's `Always:` and `Not:` lines. A test pins the hash it was
written against: `scenario(EXAMPLE, '85fe', ...)`. The SDK reports the pin
with each result (and names the test `<ID>[row]@<pinned hash>: <title>`), so an
edit to an example or its rule makes the gate report its tests `stale`, and the test itself fails with a
`SpecMismatchError` until someone reviews it against the spec and re-pins it.
Regenerating the module never changes a pin.

### Step text

A test writes each step's words as the spec has them, with a `{name}` in place
of each typed value and, in a Scenario Outline, of each `<placeholder>`:

| Spec step | The test's text |
| --- | --- |
| `Given the 10:00 slot tomorrow has 2 seats and 1 active booking` | `'the {time} slot tomorrow has {seats} seats and {active} active booking'` |
| `Then the booking is refused with "That time just filled up."` | `'the booking is refused with {message}'` |
| `Then the <slot> slot is <bookable>` (outline) | `'the {slot} slot is {bookable}'` |

- **The words must match.** The generated module carries each step's
  `pattern` (its words with `{}` for each value) and the SDK compares the
  test's text with it: every other word exactly, every value named (a literal
  `10:00` where the spec has a value does not match), each name once. A
  mismatch fails the test with a `SpecMismatchError` that shows the spec's
  words. When a step is reworded, the test fails until someone updates its
  text, and that is the moment to re-read the step's code against the new
  words: the check proves the words match, not that the code does what they
  say. The gate's behavioural checks (`require_assertions`,
  `require_values_read`) still do that part.
- **Names are the test's.** Any identifier works; `brine scaffold` suggests
  them (a placeholder's column, the unit after a number, `time`, `date`). A
  rename is a test edit, so it shows as `modified` in a sealed file.
- **Values by name.** The step function gets each `{name}`'s value: a slot
  holds the typed value written there, or for a placeholder its row's cell
  (typed when the whole cell is one value, else its text: `09:00, 10:00`,
  `hidden`). Reading a name reads every typed value in its slot, for
  `require_values_read`. A slot holding no typed value (a bare word like
  `hidden`) reads none.
- Values stay available in order too (the Vitest step context's `values`,
  the Rust accessors' index form), and reading them counts the same way.

## Commands

| Command | Does |
| --- | --- |
| `brine lint` | Checks every spec (`--json` for tools). |
| `brine fmt [--check]` | Assigns IDs, aligns tables. Nothing else changes. |
| `brine gen ts\|rust\|go [--check]` | Writes `<spec>.gen.ts` (or `<spec>.gen.rs`, `<spec>.gen.go`) next to each spec. |
| `brine checklist [ID-prefix]` | The tester's grounding: rules first, then examples. |
| `brine show [ID-prefix] [--rules]` | Examples with hashes, or just the rules. |
| `brine scaffold <ID> --out <file> [--write]` | A test skeleton using the SDK: Rust when `<file>` ends in `.rs`, Go when it ends in `.go`, else TypeScript. |
| `brine run -- <command…>` | Runs the tests as a new run: a fresh results directory and run ID for the SDKs, recorded as the latest run with its exit code and a fingerprint of the tree. Exits with the command's code. |
| `brine seal <files> [--allow-green]` | Records finished test files in `brine.seals.json`, with proof each case failed first. Later edits show as `modified`. |
| `brine seal --remove <files>` | Drops sealed files from the manifest (the tester's way to retire a test whose example left the spec). |
| `brine gate [--report out.json] [--seals path]` | Every example passes at every layer it names. |

`brine gate` reads the SDKs' results (see [Results](#results)), with JUnit
XML as a fallback for tests that use no SDK, and reports each case as:

- `pass`: a current, sealed test passed.
- `missing`: no test for this case at this layer.
- `failing`: the test failed.
- `skipped`: the test was skipped.
- `stale`: the test's `@hash` is not the spec's (the spec changed; review the test against it and re-pin).
  Also when the pin matches but the example's full hash differs from the one its sealed file recorded
  (a reworded spec that kept the 4-character pin), or the file recorded none: review, run red, re-seal.
- `modified`: a test file's digest differs from the seal manifest.
- `unsealed`: a test file is not in the manifest (when `require_seal`).
- `unproven`: no failing run was recorded when the test was sealed (when `require_red`).
- `unasserted`: an outcome step made no assertion, or its count is unknown (when `require_assertions`).
- `unread`: an outcome step did not read all its typed values (when `require_values_read`).

A case is checked in that order and gets the first status that applies (the full-hash
`stale` check needs an intact seal, so it comes after `modified` and `unsealed`).

The gate also checks every manifest entry, whether or not the results mention
it, and fails with a report-level problem (under `problems` in `--json`) when a
sealed test file no longer exists, or a sealed `<case>@<hash>` names a case that
is in no spec. Deleting an example together with its tests therefore needs a
manifest change: `brine seal --remove <file>` for a file that is gone, or
re-sealing a file after its test for the removed example is taken out (sealing
records only the cases in the latest results, so it prunes the rest).

The gate also fails, whatever the cases say, when the latest `brine run`:

- exited with a code other than `0`, or was ended by a signal
  (`[results] require_clean_exit`, on by default). A crashed test binary or a
  failure outside any `scenario()` fails the gate even if every record passed.
- ran on another tree: a file changed, appeared or was removed since the run
  started (`[results] require_current_tree`, on by default). The gate names
  the files. Change the implementation after a green run and the gate fails
  until the tests run again.

`brine seal` does not check either: it needs red runs, which exit non-zero.

## Results

Every case runs through an SDK's `scenario()`, so the SDKs report: facts, in
one format, the same for every SDK. The gate holds the policy.

```bash
brine run -- cargo test --workspace        # or: brine run -- npx vitest run
brine gate
```

`brine run` creates `<dir>/runs/<run id>/` (`dir` is `[results] dir`,
default `.brine/results`), fingerprints the tree, runs the command with
`BRINE_RESULTS_DIR` set to it (absolute) and `BRINE_RUN_ID` set to the
ID, and when the command exits, failing or not (seal needs red runs), writes
`<dir>/latest.json`:

```json
{ "version": 2, "run": "1764324915123-4242", "dir": "runs/1764324915123-4242",
  "command": ["cargo", "test"], "started": 1764324915123, "finished": 1764324921007, "exit_code": 0,
  "tree": { "source": "git", "sha256": "9f2c…", "files": 64 } }
```

| Field | Meaning |
| --- | --- |
| `version` | `2`. A `latest.json` of another version is an error: run the tests again. |
| `run`, `dir` | The run's ID, and its directory relative to the results directory. |
| `command` | What ran. |
| `started`, `finished` | Milliseconds since the Unix epoch. |
| `exit_code` | The command's exit code; `null` if a signal ended it. |
| `tree` | The tree when the run started: which files were counted (`source`), a SHA-256 over every file's path and content ID, and how many files. `null` if it could not be read (the gate then fails). |

The tree is the files git knows under the root (tracked, plus untracked files
it does not ignore), or with `[results] tree = [globs]` the files matching
those, or outside a git repo every file (skipping hidden directories, `target`
and `node_modules`). Unmodified tracked files cost nothing: their ID is git's
blob ID; others are hashed with `git hash-object`, so committing after a run
does not change the fingerprint. The seal manifest, the results directory and
`[results] junit` files never count. The run also keeps its file list in
`runs/<id>/tree.json`, so the gate can name what changed, and warns if the
command itself changed the tree. Files the tests write into the tree must be
ignored by git (or left out of `tree`), or the gate will not accept the run.

The five newest runs are kept. With several SDKs in one project, run them in
one command (`brine run -- sh -c 'cargo test && npx vitest run'`): only the
latest run counts.

### Results format

Each SDK writes one JSON object per line (JSONL), one record per case, each in
its own `.jsonl` file in `BRINE_RESULTS_DIR`, named
`<file>--<case>--<process ID>.jsonl` (`~2` for a second test claiming the same
case in the same file; the Vitest SDK adds its worker thread). Each is written
to a temporary file, then linked into place, never replacing a file already
there, so parallel workers and processes never share or overwrite a record:

```json
{"version":1,"run":"1764324915123-4242","sdk":"brine-test 0.1.0","case":"PICK-SEAT-001","example":"PICK-SEAT-001","row":null,
 "pin":"6a8a","title":"Booking the last seat","file":"src/seat.rs","outcome":"passed","message":"","at":1764324916001,
 "steps":[{"index":3,"keyword":"And","outcome":"passed","outcome_step":true,"assertions":1,"values":2,"values_read":[0,1]}]}
```

(shown on two lines; a record is one line.)

| Field | Meaning |
| --- | --- |
| `version` | `1`. |
| `run` | `BRINE_RUN_ID`, or `null` outside `brine run`. |
| `sdk` | Which SDK wrote it. |
| `case`, `example`, `row` | `case` is `example` plus `row` (`PICK-LEAD-001a`); `row` is `null` for a single `Example`. |
| `pin` | The hash the test pinned. Not the spec's: the gate compares them (`stale`). |
| `title` | The example's title. |
| `file` | The test file, relative to the project root (the nearest `brine.toml`), `/` separators. |
| `outcome`, `message` | `passed`, `failed` or `skipped`; the failure message. |
| `at` | When the case finished, milliseconds since the Unix epoch. |
| `steps` | The steps that ran, in order; empty when the case failed before any ran (stale pin, steps out of order). |
| `steps[].assertions` | Assertions the step made; `null` if the SDK could not tell. |
| `steps[].values`, `values_read` | How many typed values the step has, and the indexes the test read. |
| `steps[].outcome_step` | The SDK's view of whether it is an outcome step. The gate works this out from the spec. |

Unknown fields, another `version`, and a `case` that is not `example` plus
`row` are errors, naming the file and line. A `.jsonl` file with no records
(empty, or cut off: a test process killed while writing) is a warning naming
it, and fails the gate (and seal) under `require_run`. Parsing lives in `brine-core`
(`results`), shared by the gate and seal.

### Where results come from

- **The latest run**: the records in `latest.json`'s directory whose `run` is
  its ID. A record there with another `run` is ignored, with a warning.
- **Loose records**: `.jsonl` files directly in `[results] dir`, written when
  you set `BRINE_RESULTS_DIR` yourself (a relative path is taken from the
  project root). For each case and test file reported by both, the group (run
  or loose) that finished last wins; within a group every record counts: if
  any failed, the case is `failing`, and the detail says how many other
  records for it did not.
- **JUnit** (`[results] junit`), for tests that use no SDK: a test counts for a
  case when its name contains `<ID>[row]@<hash>`. A JUnit test for a case and
  file that an SDK record already reports is dropped: it is the same test,
  reported twice (a runner's own JUnit reporter).

With `[results] require_run = true`, only the latest run counts: loose records
are ignored, JUnit files older than the run's start are ignored, and with no
run recorded the gate fails and seal refuses. Stale or hand-written files then
do not count.

### Step policy

`require_assertions` and `require_values_read` (top level of `brine.toml`)
are checked by the gate on a passing case's step facts, the same way whatever
SDK wrote them. Outcome steps are a `Then` and every `And`/`But` after the
first `Then`, taken from the spec.

- `require_assertions`: each outcome step made at least one assertion. The
  SDKs also fail such a step at runtime; the gate checks it from the facts
  too, and fails an unknown count (Vitest under `test.concurrent`).
- `require_values_read`: each outcome step read every one of its typed
  values. This catches a `Then` that hardcodes `0` instead of checking the
  spec's `0`. Only the gate enforces it; the test does not fail. Values that
  are bare words (`hidden`, `pending`) are not typed values, so it cannot see
  them: lint warns about an outcome step with none (W002), and
  `require_typed_outcomes` makes that a lint error, which fails the gate.

JUnit carries no step facts, so with either policy on, a case known only from
JUnit is `unasserted` (or `unread`), with a detail saying so.

## Vitest SDK

`brine-test` (`import { scenario } from 'brine-test'`): `s.given(text, fn)` and the other step methods take the
step's text (see [Step text](#step-text)) and a function called with the
step's values by name, then the step itself:
`(slots, { keyword, text, values }) => ...`. The names are typed from the text
(a template-literal type), so destructuring a name the text does not have is a
compile error. It reports the same facts as the Rust SDK. Reading a name
counts as reading its slot's values; the step's `values` is a Proxy that
notes the indexes read, so destructuring (`(_, { values: [boxes] })`),
indexing and spreading all count; `values.length` does not. Assertions per step are
Vitest's `expect.getState().assertionCalls` before and after the step. With
`BRINE_RESULTS_DIR` set (`brine run -- npx vitest run`), each case
writes its record with the test file (`expect.getState().testPath`) relative
to the nearest `brine.toml`. A test skipped with `{ skip: true }` never runs
its body, so it reports nothing and the gate shows it `missing`.
The SDK needs no `@types/node`: it types the few Node APIs it uses itself
and loads them only when writing results, so it type-checks in a project
whose tests compile with other types (a Cloudflare Worker's `tsconfig`).

## Rust SDK

`brine gen rust` writes `<spec>.gen.rs` beside each spec: one `pub mod`
named after the feature's `Prefix:` in lowercase (`PICK` -> `pick`), with an
`ExampleSpec` const per example. A test file `include!`s it and uses the
`brine-test` crate (a dev-dependency):

```rust
use brine::{scenario, Steps};

include!("../../../specs/booking.gen.rs");

#[test]
fn pick_inv_002() {
    scenario(
        &pick::PICK_INV_002,
        "85fe",
        Steps::new(Troop::default())
            .given("the troop has {boxes} Samoas on hand", |t, s| t.set_on_hand("Samoas", s.int("boxes")))
            .when("a parent books {boxes} Samoas", |t, s| t.book(s.int("boxes")))
            .then("the booking is {status}", |t, s| s.assert_eq(t.status(), s.str("status")))
            .and("the troop has {left} Samoas on hand", |t, s| s.assert_eq(t.on_hand("Samoas"), s.int("left"))),
    );
}
```

- Each step method takes the step's text (see [Step text](#step-text)) and a
  function that gets the shared world (`&mut W`) and its `Step`: typed
  values by name or by index (`s.str("message")`, `s.int("seats")` or
  `s.int(1)`, `s.num(..)`, `s.money(..)` in cents, `s.date(..)`, `s.time(..)`,
  `s.values()`) and the assertions that count (`s.assert_eq`, `s.assert_ne`,
  `s.assert`, `s.assert_contains`). A name the text does not have panics,
  naming the ones it does.
- Steps bind to the spec's steps in order, their words and the pin are checked, and each failure
  leads with the step's own words and shows how far the scenario got, as in
  the Vitest SDK.
- An outcome step (`Then`, and `And`/`But` after it) must assert through its
  `Step`. A plain `assert!` still works, but it does not count.
- Each step reports its facts: the assertions it made, how many typed values
  it has, and which an accessor read (`s.values()` reads them all). The gate's
  `require_values_read` fails a case whose outcome step left one unread (see
  [Step policy](#step-policy)). Row cells read through `row.str("column")`
  do not count as reading the step's values: read them through `s`.
- `scenario_rows(&EX, "hash", |row| Steps::new(...)...)` runs every row of an
  outline as its own case (`PICK-LEAD-001a`, ...). `row.str("column")` and the
  other row accessors read the row's cells.

With `BRINE_RESULTS_DIR` set (`brine run -- cargo test` sets it), each
case writes its record (see [Results format](#results-format)) with the
test's source file from `#[track_caller]`, made relative to the project root.
A caller cannot choose it: `Runner::run` and `Runner::run_rows` (which return
results instead of panicking) take no file either, so a test can only report
for the file it is in, and that file must be sealed like any other.
A relative directory is resolved from the nearest `brine.toml`. The SDK
writes no JUnit: libtest has none on stable, and one format keeps one source
per case.

## Go SDK

`github.com/devenjarvis/brine/packages/brine`: Given/When/Then for `go test`,
standard library only, so it fits a Wails app's backend or an HTTP API alike.

```bash
go get github.com/devenjarvis/brine/packages/brine
brine gen go                                  # specs/booking.feature -> specs/booking.gen.go
brine scaffold PICK-INV-002 --out booking/booking_test.go --write
brine run -- go test ./...
```

`brine gen go` writes `<spec>.gen.go` beside each spec, in the Go package of
the spec's directory (`specs/` -> `package specs`; every spec in a directory
shares it): one `*brine.ExampleSpec` var per example, named after its ID
(`PICK_INV_002`), and `<PREFIX>_EXAMPLES` listing them. The header marks it as
generated code, so Go linters skip it. A test imports that package from its
module (`example.com/app/specs`), so the spec directory must be inside the Go
module whose tests use it: in a repo whose `go.mod` sits in a subdirectory
(`api/go.mod`), keep the specs under it (`api/specs/`).

```go
func TestPICK_INV_002(t *testing.T) {
	troop := NewTroop()
	var res Booking
	brine.Scenario(t, specs.PICK_INV_002, "85fe", brine.NewSteps().
		Given("the troop has {boxes} Samoas on hand", func(s *brine.Step) {
			troop.SetOnHand("Samoas", s.Int("boxes"))
		}).
		When("a parent books {boxes} Samoas", func(s *brine.Step) {
			res = troop.Book("Samoas", s.Int("boxes"))
		}).
		Then("the booking is {status}", func(s *brine.Step) {
			s.Equal(res.Status, s.Str("status"))
		}).
		And("the troop has {left} Samoas on hand", func(s *brine.Step) {
			s.Equal(troop.OnHand("Samoas"), s.Int("left"))
		}))
}
```

- Each step method takes the step's text (see [Step text](#step-text)) and a
  `func(s *brine.Step)`. Steps share state through the variables their
  closures capture. The `Step` gives typed values by name or by index
  (`s.Str("message")`, `s.Int("seats")` or `s.Int(1)`, `s.Num(..)`,
  `s.Money(..)` in cents as `int64`, `s.Date(..)`, `s.Time(..)`,
  `s.Values()`) and the assertions that count: `s.Equal`, `s.NotEqual`,
  `s.Assert`, `s.Contains`, `s.NoError`. A name the text does not have fails
  the step, naming the ones it does.
- `s.Equal` compares numbers by value whatever their Go types (an `int64`
  count equals `s.Int`'s `int`), and strings and bools of named types by value
  (a `type Status string` equals `s.Str`'s `string`); anything else with
  `reflect.DeepEqual`.
- Steps bind to the spec's steps in order, their words and the pin are
  checked, and each failure leads with the step's own words and shows how far
  the scenario got, as in the other SDKs. A panic in a step fails it, with
  the stack.
- An outcome step (`Then`, and `And`/`But` after it) must assert through its
  `Step`. `t.Error` or a testify assertion inside a step still fails the step
  (and `t.Fatal` or `t.Skip` stop the test with the case still reported as
  failed or skipped), but none of them counts as an assertion.
- Each step reports its facts, as in the Rust SDK, for the gate's
  `require_assertions` and `require_values_read`. Row cells read through
  `row.Str("column")` do not count as reading the step's values: read them
  through `s`.
- `brine.ScenarioRows(t, specs.EX, "hash", func(row *brine.RowSpec) *brine.Steps { ... })`
  runs every row of an outline as its own case (`PICK-LEAD-001a`, ...), all in
  the one test; declare each row's state inside the function. `row.Get`,
  `row.Str`, `row.Int`, `row.Num` and `row.Money` read the row's cells.
- `brine scaffold <ID> --out <file>_test.go` writes the `package` clause and
  the imports (the specs package's import path comes from the nearest
  `go.mod`) for a new file, then a `TestPICK_INV_002` per example.

With `BRINE_RESULTS_DIR` set (`brine run -- go test ./...` sets it), each case
writes its record (see [Results format](#results-format)) with the source file
that calls `Scenario` or `ScenarioRows` (from `runtime.Caller`, also under
`-trimpath`), made relative to the project root, the nearest `brine.toml` at
or above the package directory `go test` runs in. A caller cannot choose it: a
helper in another file that calls `Scenario` reports that file. `Runner.Run`
and `Runner.RunRows` return results instead of failing a test. `go test`
builds one binary per package, and each writes its own records (the process
ID is in the file name), so `./...` runs into one run.

## Dogfooding

Brine specs its own behaviour in `specs/`. The root `brine.toml` maps
`crates/brine-core/tests/spec_*.rs` to layer `core` and
`crates/brine-cli/tests/spec_*.rs` to `cli`, and turns on `require_run`,
`require_assertions` and `require_values_read`. CI runs
`brine fmt --check` and `brine gen rust --check` with the PR's build, and
`brine run -- cargo test --workspace` and `brine gate` with an `brine`
built from the base branch (see [Trusting the gate in
CI](#trusting-the-gate-in-ci)).

```bash
cargo run -q -p brine-cli -- run -- cargo test --workspace
cargo run -q -p brine-cli -- gate
```

## Seals and the red run

`brine seal <files>` does not touch the test files. It writes one manifest,
`brine.seals.json` at the project root:

```json
{
  "version": 2,
  "files": {
    "src/cart.test.ts": {
      "sha256": "<hex SHA-256 of the file's bytes, CRLF read as LF>",
      "examples": { "SHOP-TOTAL-001": "<hex SHA-256 of the example's text>" },
      "red": ["SHOP-TOTAL-001@ab12"]
    }
  }
}
```

File paths and example IDs are sorted and the file ends in a newline, so diffs
are stable. A `green` list appears only when `--allow-green` recorded something.
The digest covers the file's exact bytes, with only line endings normalised
(CRLF to LF): any other change, including whitespace inside a string literal or
a line break (which can change a TS program through semicolon insertion), shows
as `modified`. Format before sealing; no line of a test file is excluded.

`examples` holds, for each example the file's cases test, the full SHA-256 of
the same text its 4-character hash covers. The pin in a test is short so it is
easy to type, but 16 bits can be matched by rewording a spec (tens of thousands
of tries, well under a second); the gate compares the full hash with the spec's
and reports a difference as `stale`. Seal refuses a file whose results include a
case pinned to an old hash, or one in no spec. With no results at all,
`--allow-green` seals a file without recording any example, so its cases show
as `stale` until it is sealed after a run.

Version 1 manifests (whitespace-blind digest, no `examples`) are refused by the
gate with a message to re-seal. `brine seal` reads one and writes version 2;
files it did not re-seal then show as `modified` until they are.

The tester seals after a red run: write the tests, run them with no
implementation (they must fail) through `brine run`, then `brine seal`.
Seal reads the same results as the gate (see [Where results come
from](#where-results-come-from); with `require_run`, only the latest run's);
every case in a sealed file that failed is recorded in
`red` as `<case>@<hash>`. A case that passed, was skipped or has no result makes
seal refuse that file (a test that passes before the implementation exists proves
nothing), unless `--allow-green` is given; those cases go in `green`, visible in
the manifest diff (use it for an example that describes behaviour that already
exists). With no results at all, seal errors; `--allow-green` then records
nothing as red.

Protect the manifest separately from the test files: put `brine.seals.json`
under CODEOWNERS or branch protection owned by whoever plays the tester, so the
coder cannot change tests and re-seal them. In CI, check out the manifest from a
trusted ref (the base branch) and run `brine gate --seals path/to/that/copy`.
[Trusting the gate in CI](#trusting-the-gate-in-ci) is the full setup, as this
repo runs it.

With `require_red = true`, a case that would pass but whose `<case>@<hash>` is in
neither `red` nor `green` is `unproven`. The hash is part of the proof, so editing
the spec invalidates it: review and re-pin the test, run red, seal again.

The gate runs lint first: any lint error fails it (exit 1) and the findings are
printed, and included in `--json` and `--report` under `lint`. Lint warnings
do not fail it. It also fails when no spec file matches `specs` or the specs
hold no examples, so it cannot pass on nothing.

## Trusting the gate in CI

The gate is only as good as what it is given. If CI reads the seal manifest,
the config and the `brine` binary from the PR's own checkout, the PR can
change the judge with the code it judges:

- **The manifest.** A coder weakens a sealed test, runs `brine seal
  --allow-green` on it and commits both. The gate reads the new manifest, finds
  the new digest and passes. Against the base branch's manifest the same tree
  fails: the file is `modified`.
- **The config.** `require_seal = false` in the PR's `brine.toml` switches
  seals off.
- **The binary.** A PR that edits the gate (here, `crates/brine-core`) is
  judged by the edited gate if CI builds `brine` from the PR.

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) closes these. Copy its
shape:

1. **`trusted-brine`** checks out the base branch (on a push to `main`, the
   pushed commit) and builds `brine` there, cached by commit. It uploads the
   binary with that ref's `brine.seals.json`, `brine.toml` and
   `.github/CODEOWNERS`. No PR code runs in this job.
2. **`test`** runs the PR's tests through the trusted binary:
   `brine run -- cargo test --workspace`, and uploads `.brine/results`.
3. **`gate`** checks out the PR's tree on a fresh runner, which runs no PR
   code, and runs the trusted `brine gate --seals <base manifest>`. If the
   PR leaves the manifest and the config unchanged, the base copies are the
   PR's copies and that is all. If it changes either, it is a **re-seal**,
   below.

On a push to `main` there is no base ref: `main` is already trusted, so the
gate uses its own manifest and config.

Brine's own workflow builds `brine` from source because it is developing it.
A project that only uses Brine can have `trusted-brine` download a release
binary at a pinned version instead, and check it against the `.sha256` published
next to it. The base branch's workflow names the version, so a PR cannot choose it:

```yaml
      - name: brine, pinned (the base branch's choice)
        env:
          BRINE_VERSION: v0.1.0
        run: |
          set -euo pipefail
          name="brine-$BRINE_VERSION-x86_64-unknown-linux-musl"
          base="https://github.com/devenjarvis/brine/releases/download/$BRINE_VERSION"
          curl -sSfL --remote-name-all "$base/$name.tar.gz" "$base/$name.tar.gz.sha256"
          sha256sum -c "$name.tar.gz.sha256"
          tar -xzf "$name.tar.gz"
          mkdir -p trusted && cp "$name/brine" trusted/brine
```

Each binary also carries a GitHub build attestation: `gh attestation verify
<file> --repo devenjarvis/brine` shows it was built by this repository's release
workflow.

### Re-sealing

A PR that re-seals (new tests sealed after their red run, a spec edit that
changed a pin, a config change) cannot pass against the base manifest. Such a
PR needs the tester's say-so, in a form the coder cannot produce:

- `brine.seals.json` and `brine.toml` are in
  [`.github/CODEOWNERS`](.github/CODEOWNERS), owned by whoever plays the tester.
- The `gate` job reads the owners of `/brine.seals.json` from the **base
  branch's** CODEOWNERS (user handles only, not teams). Until one of them
  submits an approving review of the PR's **head commit**, the job gates with
  the base copies (so the report shows what changed) and then fails, even if
  that gate passed: a manifest or config change that merged unreviewed would
  become the trusted copy for every later PR.
- The approving review re-runs CI (`pull_request_review`), and the gate then
  uses the PR's manifest and config, still with the trusted binary. A new push
  or a dismissed review undoes the approval.

So the tester's loop is: write the tests, run them red, `brine seal`,
commit the tests and the manifest, review the PR's manifest diff, approve. GitHub does
not let you approve your own PR, so with a single code owner a re-seal PR the
owner wrote needs another code owner or an admin merge (bypassing the required
check), which is deliberate and visible.

### What CODEOWNERS must cover

Everything that decides what the gate checks or how:

| Path | Why |
|------|-----|
| `specs/` | The behaviour itself. |
| `brine.seals.json`, `brine.toml` | What is sealed and which policies hold. |
| `crates/brine-test/` or another SDK path (only if you vendor the SDK instead of installing it) | It writes the results the gate reads. |
| Your manifests and lockfiles (`Cargo.toml`/`Cargo.lock`, `package.json`/`package-lock.json`, `go.mod`/`go.sum`) | They pin which SDK version writes the results, and which gate is built. |
| `.github/` | The workflow is the trust setup; a PR runs its own copy of it. |

CODEOWNERS binds only with branch protection (or a ruleset) on the default
branch that requires a pull request, **requires review from code owners**, and
makes `gate` a required status check. Without those it is a list of names.

### What stays trusted to review

- **The SDK under test.** Brine dogfoods itself, so its tests use the PR's
  `crates/brine-test`: a PR that makes `Step::assert_eq` never fail would
  have its own tests judged by that SDK. The trusted gate does not see this;
  code review of `crates/brine-test` does (it is under CODEOWNERS). A project
  that uses a published SDK pins it in its lockfile, which is under CODEOWNERS
  too.
- **The test job.** The PR's tests run arbitrary code and write the results;
  code that forged results would be in the diff. The gate job runs on another
  runner, so they cannot replace the binary or the manifest it uses.
- **The identity.** All of this rests on the coder not acting as the tester.
  Give coding agents their own account or GitHub App, never the code owner's
  credentials.
- **Format changes.** The gate is the base branch's, so a PR that changes the
  results format, or a gate feature its own tests need, fails until the gate
  side lands first. Land it in two PRs.

## Configuration (`brine.toml`)

```toml
specs = ["specs/**/*.feature"]
require_seal = true
require_red = true   # a passing case needs a failing run recorded at seal time
require_assertions = true    # every outcome step asserted (from the SDKs' step facts)
require_values_read = true   # every outcome step read all its typed values
require_typed_outcomes = true   # an outcome step with no typed value is a lint error, not a warning

[[layer]]            # first match wins: narrower globs first
name = "ui"
tests = ["src/**/*.svelte.test.ts"]

[[layer]]
name = "api"
tests = ["workers/api/src/**/*.test.ts"]

[results]
dir = ".brine/results"   # SDK results; `brine run` puts runs/<id> here (the default)
require_run = true          # only the latest `brine run` counts
require_clean_exit = true   # the latest run's command exited 0 (the default)
require_current_tree = true # the tree is as it was when the latest run started (the default)
tree = ["src/**", "tests/**"]  # the files the fingerprint covers (default: git's files)
# JUnit, for tests that use no SDK:
junit = ["reports/junit/*.xml"]
# Runners started in a sub-package report paths relative to it:
base = { "reports/junit/worker.xml" = "workers/api" }
```

Unknown keys (at any level) and globs that do not compile are errors when the
config loads, naming the key or pattern, so a typo like `require_seals` cannot
silently turn a check off.

## Claude Code plugin

`plugin/` is a Claude Code plugin, so repos that use Brine install the agent
workflow instead of copying it:

```
/plugin marketplace add devenjarvis/brine
/plugin install brine@brine
```

`/brine:spec` runs a behavior change end to end: it drafts the spec with the
person and asks the questions that matter, the `brine:tester` agent writes and
seals tests from the spec alone, and the `brine:coder` agent makes the gate
pass. `/brine:setup` adopts Brine in a repo. What differs per repo (commands,
layers, what the tester may read, solo or team) lives in a `## Brine` section
of its `CLAUDE.md`. See [`plugin/README.md`](plugin/README.md).

## Development

```bash
cargo test                       # unit, gate, conformance, SDK and dogfood tests
BRINE_BLESS=1 cargo test      # rewrite conformance goldens (review the diff)
cargo install --path crates/brine-cli
scripts/set-version.sh --check   # every package's version agrees (scripts/set-version.sh X.Y.Z bumps them)
cd packages/brine && go vet ./... && go test ./...
cd packages/vitest && npm install --legacy-peer-deps && npx vitest run && npm run check
cd conformance/gherkin && npm install && npm run check   # valid Gherkin, by Cucumber's parser
```

## Not built yet

- Async steps in the Rust SDK.
- Property tests from `Always:` lines.
- Editor support beyond Gherkin's own (diagnostics from `brine lint`).
