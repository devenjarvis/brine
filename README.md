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
| `crates/exemplar-core` | Parser, linter, formatter, resolver, TS generator, scaffold, seal, gate. A library, so every front end reads specs the same way. |
| `crates/exemplar-cli` | The `exemplar` binary. |
| `packages/vitest` | `@exemplar/vitest`: `scenario()` / `scenario.rows()` for Vitest. Outcome steps (`Then`, and `And`/`But` after it) must assert: one that calls no `expect` fails the test. |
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
written against: `scenario(EXAMPLE, '85fe', ...)`. Tests are named
`<ID>[row]@<pinned hash>: <title>`, so an edit to an example or its rule makes
the gate report its tests `stale`, and the test itself fails with a
`SpecMismatchError` until someone reviews it against the spec and re-pins it.
Regenerating the module never changes a pin.

## Commands

| Command | Does |
| --- | --- |
| `exemplar lint` | Checks every spec (`--json` for tools). |
| `exemplar fmt [--check]` | Assigns IDs, aligns tables. Nothing else changes. |
| `exemplar gen ts [--check]` | Writes `<spec>.gen.ts` next to each spec. |
| `exemplar checklist [ID-prefix]` | The tester's grounding: rules first, then examples. |
| `exemplar show [ID-prefix] [--rules]` | Examples with hashes, or just the rules. |
| `exemplar scaffold <ID> --out <file> [--write]` | A test skeleton using the SDK. |
| `exemplar seal <files> [--allow-green]` | Records finished test files in `exemplar.seals.json`, with proof each case failed first. Later edits show as `modified`. |
| `exemplar gate [--report out.json] [--seals path]` | Every example passes at every layer it names. |

`exemplar gate` reads JUnit XML (any runner can write it) and reports each
case as:

- `pass`: a current, sealed test passed.
- `missing`: no test for this case at this layer.
- `failing`: the test failed.
- `skipped`: the test was skipped.
- `stale`: the test's `@hash` is not the spec's (the spec changed; review the test against it and re-pin).
- `modified`: a test file's digest differs from the seal manifest.
- `unsealed`: a test file is not in the manifest (when `require_seal`).
- `unproven`: no failing run was recorded when the test was sealed (when `require_red`).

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
implementation (they must fail), then `exemplar seal`. Seal reads the JUnit
results from `[results]`; every case in a sealed file that failed is recorded in
`red` as `<case>@<hash>`. A case that passed, was skipped or has no result makes
seal refuse that file (a test that passes before the implementation exists proves
nothing), unless `--allow-green` is given; those cases go in `green`, visible in
the manifest diff (use it for an example that describes behaviour that already
exists). With no JUnit results at all, seal errors; `--allow-green` then records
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

[[layer]]            # first match wins: narrower globs first
name = "ui"
tests = ["src/**/*.svelte.test.ts"]

[[layer]]
name = "api"
tests = ["workers/api/src/**/*.test.ts"]

[results]
junit = ["reports/junit/*.xml"]
# Runners started in a sub-package report paths relative to it:
base = { "reports/junit/worker.xml" = "workers/api" }
```

Unknown keys (at any level) and globs that do not compile are errors when the
config loads, naming the key or pattern, so a typo like `require_seals` cannot
silently turn a check off.

## Development

```bash
cargo test                       # unit, gate and conformance tests
EXEMPLAR_BLESS=1 cargo test      # rewrite conformance goldens (review the diff)
cargo install --path crates/exemplar-cli
cd packages/vitest && npm install --legacy-peer-deps && npx vitest run && npx tsc --noEmit
cd conformance/gherkin && npm install && npm run check   # valid Gherkin, by Cucumber's parser
```

## Not built yet

- Go SDK (`exemplar gen go` and a `spec.Scenario` package for `go test -json`).
- Property tests from `Always:` lines.
- Editor support beyond Gherkin's own (diagnostics from `exemplar lint`).
- Publishing: crates.io, npm, and prebuilt binaries for CI.
