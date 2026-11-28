# Exemplar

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
      Then the booking is pending
      And the troop has -1 Samoas on hand
```

```ts
scenario(PICK_INV_002, '85fe', (s) => {
	s.given(({ values: [boxes] }) => setOnHand('Samoas', boxes));
	s.when(async ({ values: [boxes] }) => (res = await book({ samoas: boxes })));
	s.then(() => expect(res.body.request.status).toBe('pending'));
	s.and(({ values: [boxes] }) => expect(onHand('Samoas')).toBe(boxes));
});
```

## What's here

| Path | What |
| --- | --- |
| `crates/exemplar-core` | Parser, linter, formatter, resolver, TS and Rust generators, scaffold, seal, gate. A library, so every front end reads specs the same way. |
| `crates/exemplar-cli` | The `exemplar` binary. |
| `crates/exemplar-test` | The Rust SDK: `scenario()` / `scenario_rows()` for `cargo test`, reporting each case to the gate. See [Rust SDK](#rust-sdk). |
| `packages/vitest` | `@exemplar/vitest`: `scenario()` / `scenario.rows()` for Vitest, reporting each case to the gate. Outcome steps (`Then`, and `And`/`But` after it) must assert: one that calls no `expect` fails the test. |
| `specs/` | Exemplar's own specs, tested with the Rust SDK and gated in CI. See [Dogfooding](#dogfooding). |
| `conformance/cases` | Golden inputs and outputs every implementation must match. |
| `conformance/gherkin` | Checks every conformance file with Cucumber's own Gherkin parser. |

## The format

Specs are `.feature` files in valid Gherkin, so editors, GitHub and Cucumber
tooling all read them. Exemplar reads the same files strictly:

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
- ID tags are written by `exemplar fmt` (`@<PREFIX>-<NNN>`) and never change.
- Typed values: `"quoted"` strings, `$22.50` money (integer cents in code),
  `2026-03-02` dates, `15:30` times, numbers.
- Strict: lint rejects hedging words outside quotes (`should`, `may`, `TBD`,
  `correctly`...), examples without a `Then`, placeholders without a column,
  unknown layers, rules nobody checks, and two features sharing a `Prefix:`.

Each example has a 4-character hash over its own text and its rule's text,
including the rule's `Always:` and `Not:` lines. A test pins the hash it was
written against: `scenario(EXAMPLE, '85fe', ...)`. The SDK reports the pin
with each result (and names the test `<ID>[row]@<pinned hash>: <title>`), so an
edit to an example or its rule makes the gate report its tests `stale`, and the test itself fails with a
`SpecMismatchError` until someone reviews it against the spec and re-pins it.
Regenerating the module never changes a pin.

## Commands

| Command | Does |
| --- | --- |
| `exemplar lint` | Checks every spec (`--json` for tools). |
| `exemplar fmt [--check]` | Assigns IDs, aligns tables. Nothing else changes. |
| `exemplar gen ts\|rust [--check]` | Writes `<spec>.gen.ts` (or `<spec>.gen.rs`) next to each spec. |
| `exemplar checklist [ID-prefix]` | The tester's grounding: rules first, then examples. |
| `exemplar show [ID-prefix] [--rules]` | Examples with hashes, or just the rules. |
| `exemplar scaffold <ID> --out <file> [--write]` | A test skeleton using the SDK: Rust when `<file>` ends in `.rs`, else TypeScript. |
| `exemplar run -- <command…>` | Runs the tests as a new run: a fresh results directory and run ID for the SDKs, recorded as the latest run with its exit code and a fingerprint of the tree. Exits with the command's code. |
| `exemplar seal <files> [--allow-green]` | Records finished test files in `exemplar.seals.json`, with proof each case failed first. Later edits show as `modified`. |
| `exemplar gate [--report out.json] [--seals path]` | Every example passes at every layer it names. |

`exemplar gate` reads the SDKs' results (see [Results](#results)), with JUnit
XML as a fallback for tests that use no SDK, and reports each case as:

- `pass`: a current, sealed test passed.
- `missing`: no test for this case at this layer.
- `failing`: the test failed.
- `skipped`: the test was skipped.
- `stale`: the test's `@hash` is not the spec's (the spec changed; review the test against it and re-pin).
- `modified`: a test file's digest differs from the seal manifest.
- `unsealed`: a test file is not in the manifest (when `require_seal`).
- `unproven`: no failing run was recorded when the test was sealed (when `require_red`).
- `unasserted`: an outcome step made no assertion, or its count is unknown (when `require_assertions`).
- `unread`: an outcome step did not read all its typed values (when `require_values_read`).

A case is checked in that order and gets the first status that applies.

The gate also fails, whatever the cases say, when the latest `exemplar run`:

- exited with a code other than `0`, or was ended by a signal
  (`[results] require_clean_exit`, on by default). A crashed test binary or a
  failure outside any `scenario()` fails the gate even if every record passed.
- ran on another tree: a file changed, appeared or was removed since the run
  started (`[results] require_current_tree`, on by default). The gate names
  the files. Change the implementation after a green run and the gate fails
  until the tests run again.

`exemplar seal` does not check either: it needs red runs, which exit non-zero.

## Results

Every case runs through an SDK's `scenario()`, so the SDKs report: facts, in
one format, the same for every SDK. The gate holds the policy.

```bash
exemplar run -- cargo test --workspace        # or: exemplar run -- npx vitest run
exemplar gate
```

`exemplar run` creates `<dir>/runs/<run id>/` (`dir` is `[results] dir`,
default `.exemplar/results`), fingerprints the tree, runs the command with
`EXEMPLAR_RESULTS_DIR` set to it (absolute) and `EXEMPLAR_RUN_ID` set to the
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
one command (`exemplar run -- sh -c 'cargo test && npx vitest run'`): only the
latest run counts.

### Results format

Each SDK writes one JSON object per line (JSONL), one record per case, each in
its own `.jsonl` file in `EXEMPLAR_RESULTS_DIR`, named
`<file>--<case>--<process ID>.jsonl` (`~2` for a second test claiming the same
case in the same file; the Vitest SDK adds its worker thread). Each is written
to a temporary file, then linked into place, never replacing a file already
there, so parallel workers and processes never share or overwrite a record:

```json
{"version":1,"run":"1764324915123-4242","sdk":"exemplar-test 0.1.0","case":"PICK-SEAT-001","example":"PICK-SEAT-001","row":null,
 "pin":"6a8a","title":"Booking the last seat","file":"src/seat.rs","outcome":"passed","message":"","at":1764324916001,
 "steps":[{"index":3,"keyword":"And","outcome":"passed","outcome_step":true,"assertions":1,"values":2,"values_read":[0,1]}]}
```

(shown on two lines; a record is one line.)

| Field | Meaning |
| --- | --- |
| `version` | `1`. |
| `run` | `EXEMPLAR_RUN_ID`, or `null` outside `exemplar run`. |
| `sdk` | Which SDK wrote it. |
| `case`, `example`, `row` | `case` is `example` plus `row` (`PICK-LEAD-001a`); `row` is `null` for a single `Example`. |
| `pin` | The hash the test pinned. Not the spec's: the gate compares them (`stale`). |
| `title` | The example's title. |
| `file` | The test file, relative to the project root (the nearest `exemplar.toml`), `/` separators. |
| `outcome`, `message` | `passed`, `failed` or `skipped`; the failure message. |
| `at` | When the case finished, milliseconds since the Unix epoch. |
| `steps` | The steps that ran, in order; empty when the case failed before any ran (stale pin, steps out of order). |
| `steps[].assertions` | Assertions the step made; `null` if the SDK could not tell. |
| `steps[].values`, `values_read` | How many typed values the step has, and the indexes the test read. |
| `steps[].outcome_step` | The SDK's view of whether it is an outcome step. The gate works this out from the spec. |

Unknown fields, another `version`, and a `case` that is not `example` plus
`row` are errors, naming the file and line. A `.jsonl` file with no records
(empty, or cut off: a test process killed while writing) is a warning naming
it, and fails the gate (and seal) under `require_run`. Parsing lives in `exemplar-core`
(`results`), shared by the gate and seal.

### Where results come from

- **The latest run**: the records in `latest.json`'s directory whose `run` is
  its ID. A record there with another `run` is ignored, with a warning.
- **Loose records**: `.jsonl` files directly in `[results] dir`, written when
  you set `EXEMPLAR_RESULTS_DIR` yourself (a relative path is taken from the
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

`require_assertions` and `require_values_read` (top level of `exemplar.toml`)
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
  them.

JUnit carries no step facts, so with either policy on, a case known only from
JUnit is `unasserted` (or `unread`), with a detail saying so.

## Vitest SDK

`@exemplar/vitest` reports the same facts. Each step's `values` is a Proxy that
notes the indexes read, so destructuring (`({ values: [boxes] })`), indexing
and spreading all count; `values.length` does not. Assertions per step are
Vitest's `expect.getState().assertionCalls` before and after the step. With
`EXEMPLAR_RESULTS_DIR` set (`exemplar run -- npx vitest run`), each case
writes its record with the test file (`expect.getState().testPath`) relative
to the nearest `exemplar.toml`. A test skipped with `{ skip: true }` never runs
its body, so it reports nothing and the gate shows it `missing`.

## Rust SDK

`exemplar gen rust` writes `<spec>.gen.rs` beside each spec: one `pub mod`
named after the feature's `Prefix:` in lowercase (`PICK` -> `pick`), with an
`ExampleSpec` const per example. A test file `include!`s it and uses the
`exemplar-test` crate (a dev-dependency):

```rust
use exemplar_test::{scenario, Steps};

include!("../../../specs/booking.gen.rs");

#[test]
fn pick_inv_002() {
    scenario(
        &pick::PICK_INV_002,
        "85fe",
        Steps::new(Troop::default())
            .given(|t, s| t.set_on_hand("Samoas", s.int(0)))
            .when(|t, s| t.book(s.int(0)))
            .then(|t, s| s.assert_eq(t.status(), "pending"))
            .and(|t, s| s.assert_eq(t.on_hand("Samoas"), s.int(0))),
    );
}
```

- Each step function gets the shared world (`&mut W`) and its `Step`: typed
  values (`s.str(i)`, `s.int(i)`, `s.num(i)`, `s.money(i)` in cents,
  `s.date(i)`, `s.time(i)`, `s.values()`) and the assertions that count
  (`s.assert_eq`, `s.assert_ne`, `s.assert`, `s.assert_contains`).
- Steps bind to the spec's steps in order, the pin is checked, and each failure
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

With `EXEMPLAR_RESULTS_DIR` set (`exemplar run -- cargo test` sets it), each
case writes its record (see [Results format](#results-format)) with the
test's source file from `#[track_caller]`, made relative to the project root.
A caller cannot choose it: `Runner::run` and `Runner::run_rows` (which return
results instead of panicking) take no file either, so a test can only report
for the file it is in, and that file must be sealed like any other.
A relative directory is resolved from the nearest `exemplar.toml`. The SDK
writes no JUnit: libtest has none on stable, and one format keeps one source
per case.

## Dogfooding

Exemplar specs its own behaviour in `specs/`. The root `exemplar.toml` maps
`crates/exemplar-core/tests/spec_*.rs` to layer `core` and
`crates/exemplar-cli/tests/spec_*.rs` to `cli`, and turns on `require_run`,
`require_assertions` and `require_values_read`. CI runs
`exemplar run -- cargo test --workspace`, then `exemplar fmt --check`,
`exemplar gen rust --check` and `exemplar gate`.

```bash
cargo run -q -p exemplar-cli -- run -- cargo test --workspace
cargo run -q -p exemplar-cli -- gate
```

## Seals and the red run

`exemplar seal <files>` does not touch the test files. It writes one manifest,
`exemplar.seals.json` at the project root:

```json
{
  "version": 1,
  "files": {
    "src/cart.test.ts": {
      "sha256": "<hex SHA-256 of the file with whitespace removed>",
      "red": ["SHOP-TOTAL-001@ab12"]
    }
  }
}
```

File paths are sorted and the file ends in a newline, so diffs are stable. A
`green` list appears only when `--allow-green` recorded something. The digest
ignores whitespace (format before sealing); no line of a test file is excluded.

The tester seals after a red run: write the tests, run them with no
implementation (they must fail) through `exemplar run`, then `exemplar seal`.
Seal reads the same results as the gate (see [Where results come
from](#where-results-come-from); with `require_run`, only the latest run's);
every case in a sealed file that failed is recorded in
`red` as `<case>@<hash>`. A case that passed, was skipped or has no result makes
seal refuse that file (a test that passes before the implementation exists proves
nothing), unless `--allow-green` is given; those cases go in `green`, visible in
the manifest diff (use it for an example that describes behaviour that already
exists). With no results at all, seal errors; `--allow-green` then records
nothing as red.

Protect the manifest separately from the test files: put `exemplar.seals.json`
under CODEOWNERS or branch protection owned by whoever plays the tester, so the
coder cannot change tests and re-seal them. In CI, check out the manifest from a
trusted ref (the base branch) and run `exemplar gate --seals path/to/that/copy`.

With `require_red = true`, a case that would pass but whose `<case>@<hash>` is in
neither `red` nor `green` is `unproven`. The hash is part of the proof, so editing
the spec invalidates it: review and re-pin the test, run red, seal again.

The gate runs lint first: any lint error fails it (exit 1) and the findings are
printed, and included in `--json` and `--report` under `lint`. Lint warnings
do not fail it. It also fails when no spec file matches `specs` or the specs
hold no examples, so it cannot pass on nothing.

## Configuration (`exemplar.toml`)

```toml
specs = ["specs/**/*.feature"]
require_seal = true
require_red = true   # a passing case needs a failing run recorded at seal time
require_assertions = true    # every outcome step asserted (from the SDKs' step facts)
require_values_read = true   # every outcome step read all its typed values

[[layer]]            # first match wins: narrower globs first
name = "ui"
tests = ["src/**/*.svelte.test.ts"]

[[layer]]
name = "api"
tests = ["workers/api/src/**/*.test.ts"]

[results]
dir = ".exemplar/results"   # SDK results; `exemplar run` puts runs/<id> here (the default)
require_run = true          # only the latest `exemplar run` counts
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

## Development

```bash
cargo test                       # unit, gate, conformance, SDK and dogfood tests
EXEMPLAR_BLESS=1 cargo test      # rewrite conformance goldens (review the diff)
cargo install --path crates/exemplar-cli
cd packages/vitest && npm install --legacy-peer-deps && npx vitest run && npx tsc --noEmit
cd conformance/gherkin && npm install && npm run check   # valid Gherkin, by Cucumber's parser
```

## Not built yet

- Async steps in the Rust SDK.
- Go SDK (`exemplar gen go` and a `spec.Scenario` package for `go test -json`).
- Property tests from `Always:` lines.
- Editor support beyond Gherkin's own (diagnostics from `exemplar lint`).
- Publishing: crates.io, npm, and prebuilt binaries for CI.
