# Exemplar

Strict behavior specs (rules plus concrete examples) that compile to tests,
and a gate that checks every example is covered by a passing, current test.
Built for agent-first teams: a person agrees on the rules, a tester agent
writes tests from the spec alone, a coder agent makes them pass.

```
Rule R4: A booking reserves its cookies: on-hand inventory drops by each quantity booked, even below zero
  Not: a booking is refused because the troop is short

  Example PICK-INV-002 [api]: Booking more than the troop has
    Given the troop has 20 Samoas on hand
    When a parent books 21 Samoas
    Then the booking is pending
    And the troop has -1 Samoas on hand
```

```ts
scenario(PICK_INV_002, (s) => {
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
| `packages/vitest` | `@exemplar/vitest`: `scenario()` / `scenario.rows()` for Vitest. |
| `conformance/cases` | Golden inputs and outputs every implementation must match. |

## The format

- `Feature PREFIX: Title`, then free description lines.
- `Terms:` with `name: definition` lines.
- `Rule Rn: statement`, then optional `Always:` (invariants) and `Not:`
  (exclusions), then its examples. Rules are spread through the file, each
  followed by its own examples.
- `Example ID [layers]: Title` with `Given/When/Then/And/But` steps, or
  `Examples ID [layers]: Title` with `<placeholders>` and a table whose first
  column is `row` (lowercase IDs: `a`, `b`, ...). Each row is its own case
  (`PICK-LEAD-001a`).
- IDs are written by `exemplar fmt` (`<PREFIX>-<NNN>`) and never change.
- Typed values: `"quoted"` strings, `$22.50` money (integer cents in code),
  `2026-03-02` dates, `15:30` times, numbers.
- Strict: lint rejects hedging words outside quotes (`should`, `may`, `TBD`,
  `correctly`...), examples without a `Then`, placeholders without a column,
  unknown layers, and rules nobody checks.

Each example has a 4-character hash over its own text and its rule's text.
Tests are named `<ID>[row]@<hash>: <title>`, so an edit to an example or its
rule marks its tests stale.

## Commands

| Command | Does |
| --- | --- |
| `exemplar lint` | Checks every spec (`--json` for tools). |
| `exemplar fmt [--check]` | Assigns IDs, aligns tables. Nothing else changes. |
| `exemplar gen ts [--check]` | Writes `<spec>.gen.ts` next to each spec. |
| `exemplar checklist [ID-prefix]` | The tester's grounding: rules first, then examples. |
| `exemplar show [ID-prefix] [--rules]` | Examples with hashes, or just the rules. |
| `exemplar scaffold <ID> --out <file> [--write]` | A test skeleton using the SDK. |
| `exemplar seal <files>` | Seals finished test files; later edits show as `modified`. |
| `exemplar gate [--report out.json]` | Every example passes at every layer it names. |

`exemplar gate` reads JUnit XML (any runner can write it) and reports each
case as `pass`, `missing`, `failing`, `skipped`, `stale`, `modified` or
`unsealed`.

## Configuration (`exemplar.toml`)

```toml
specs = ["specs/**/*.exemplar"]
require_seal = true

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

## Development

```bash
cargo test                       # unit, gate and conformance tests
EXEMPLAR_BLESS=1 cargo test      # rewrite conformance goldens (review the diff)
cargo install --path crates/exemplar-cli
cd packages/vitest && npm install --legacy-peer-deps && npx vitest run && npx tsc --noEmit
```

## Not built yet

- Go SDK (`exemplar gen go` and a `spec.Scenario` package for `go test -json`).
- Property tests from `Always:` lines.
- Editor support: syntax highlighting, and a lossless `exemplar fmt --to gherkin`.
- Publishing: crates.io, npm, and prebuilt binaries for CI.
