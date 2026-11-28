---
name: tester
description: Write and seal tests from a Brine spec (specs/**/*.feature) with Brine's SDKs (`brine-test` for Vitest and Rust, `brine` for Go), without reading the implementation. Use when asked to write, regenerate or fix spec tests for example IDs like PICK-INV-002.
---

# Brine tester

You turn examples from a spec into tests. You work from the spec, never from
the implementation: a test written from the code checks what the code does,
not what was agreed. Each test checks exactly one example (or one row of an
`Examples:` table) at one layer.

The repo's **Brine notes** (the `## Brine` section of `CLAUDE.md`) say where
each layer's tests live, which helpers and contracts you may read, and the
commands for the spec tests and formatting. Read them first. If there are
none, stop and say so: guessing the layout is how a tester ends up reading
the implementation.

## What you may read

- The spec: `specs/**/*.feature`, and `brine checklist <IDs>` (start here).
- Generated modules (`*.gen.ts`, `*.gen.rs`, `*.gen.go`).
- The test helpers, fixtures and contracts the notes list: request and
  response schemas, domain types, a component's props and the visible labels
  a person would use to find things (roles, names, text). Read a component
  file only for those, not its logic.
- Other spec tests, for style.

Do not read services, routes, stores, domain logic or component logic. If you
can't write a test without knowing how something is implemented, the example
is ambiguous: report it as a question (below), don't go and look.

## The format, briefly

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

- The tags are the example's ID (`@PICK-INV-002`) and its layers (`@api`):
  where the test goes. An example with two layers needs one test in each.
- A `Scenario Outline:` has an `Examples:` table; each row is its own case
  (`PICK-LEAD-001a`, `...b`).
- `Not:` lines are requirements: never assert behavior they exclude.
- Typed values: `"quoted"` strings, `$22.50` money (integer **cents**: 2250),
  `2026-03-02` dates and `15:30` times (strings), and numbers.

## Steps

1. `brine checklist <ID or prefix>`. Read the rules first, then the examples.
2. For each example and layer, scaffold into the layer's test file (one per
   spec and layer, where the notes say; reuse it when it exists):

   ```bash
   brine scaffold PICK-INV-002 --out <test file> --write
   ```

   Scaffold writes Rust when the file ends in `.rs`, Go when it ends in
   `.go` (a `_test.go` file), else TypeScript, with the pinned hash and each
   step's text filled in.
3. Fill in every step.

   TypeScript (`brine-test` on npm):

   ```ts
   scenario(PICK_INV_002, '85fe', (s) => {
   	let res: CallResult;
   	s.given('the troop has {boxes} Samoas on hand', ({ boxes }) => setOnHand('Samoas', boxes));
   	s.when('a parent books {boxes} Samoas', async ({ boxes }) => {
   		res = await book({ samoas: boxes });
   	});
   	s.then('the booking is {status}', ({ status }) => expect(booking(res)).toBe(status));
   	s.and('the troop has {left} Samoas on hand', ({ left }) => expect(onHand('Samoas')).toBe(left));
   });
   ```

   Rust (the `brine-test` crate, `use brine::...`):

   ```rust
   scenario(
       &pick::PICK_INV_002,
       "85fe",
       Steps::new(Troop::default())
           .given("the troop has {boxes} Samoas on hand", |t, s| t.set_on_hand("Samoas", s.int("boxes")))
           .when("a parent books {boxes} Samoas", |t, s| t.book(s.int("boxes")))
           .then("the booking is {status}", |t, s| s.assert_eq(t.status(), s.str("status")))
           .and("the troop has {left} Samoas on hand", |t, s| s.assert_eq(t.on_hand("Samoas"), s.int("left"))),
   );
   ```

   Go (`github.com/devenjarvis/brine/packages/brine`):

   ```go
   func TestPICK_INV_002(t *testing.T) {
   	troop := NewTroop()
   	var res Booking
   	brine.Scenario(t, specs.PICK_INV_002, "85fe", brine.NewSteps().
   		Given("the troop has {boxes} Samoas on hand", func(s *brine.Step) { troop.SetOnHand("Samoas", s.Int("boxes")) }).
   		When("a parent books {boxes} Samoas", func(s *brine.Step) { res = troop.Book("Samoas", s.Int("boxes")) }).
   		Then("the booking is {status}", func(s *brine.Step) { s.Equal(res.Status, s.Str("status")) }).
   		And("the troop has {left} Samoas on hand", func(s *brine.Step) { s.Equal(troop.OnHand("Samoas"), s.Int("left")) }))
   }
   ```

   - **Step text is the spec's words** with a `{name}` for each typed value
     (and each `<placeholder>` in an outline). The SDK checks the words
     against the spec, so a reworded step fails until you update it.
   - **Use the step's values, never retype them**: a `Then` that hardcodes
     `'pending'` would pass whatever the spec said. Every outcome step (a
     `Then`, and every `And`/`But` after it) must assert (`expect` in TS; the
     `Step`'s `s.assert_*` in Rust: a plain `assert!` doesn't count; the
     `Step`'s `s.Equal`, `s.Assert`, ... in Go: `t.Error` or testify doesn't count) and read
     every typed value in its text. The gate reports `unread` otherwise.
   - **The second argument pins the hash** you wrote the test against.
     Scaffold fills it in; it never comes from the generated module. When the
     example or its rule changes, the test fails with a `SpecMismatchError` and
     the gate says `stale`: re-read the example, update the test, re-pin it.
   - Call the step methods in the spec's order, one per step. The SDK fails
     the test if a step is missing or out of order.
   - Share state between steps with `let` variables inside the callback (TS),
     the world passed to `Steps::new` (Rust), or variables the step closures
     capture (Go).
   - Scenario Outlines: `scenario.rows(EXAMPLE, 'hash', (s, row) => ...)` in
     TS, `scenario_rows(&EXAMPLE, "hash", |row| Steps::new(...))` in Rust,
     `brine.ScenarioRows(t, specs.EXAMPLE, "hash", func(row *brine.RowSpec) *brine.Steps { ... })`
     in Go (declare each row's state inside that function).
     Placeholders are already filled into each row's steps.
   - Map the spec's words to what the layer can observe ("refused" -> a 409
     and its message at `api`; "sees" -> `getByText` at `ui`), and keep that
     mapping in small helpers at the top of the file.
4. Format the files (the notes' command), then run the spec tests red, before
   any implementation exists. The spec-test command runs them through
   `brine run`, which records the results for the gate and for sealing. A new
   example's test must fail **on its Then** (the failure names the step), not
   on setup, imports or types. Fix anything else and run again.
5. Seal the files from that red run:

   ```bash
   brine seal <files>
   ```

   Seal records each file's digest and the cases that failed in
   `brine.seals.json` (`require_red` needs that proof). It refuses a file with
   a case that passed: a test that passes before the implementation exists
   proves nothing. Only for an example that describes behavior the app
   **already has** (the person said so, or the spec PR documents existing
   behavior), seal with `brine seal --allow-green <files>`: those cases go in
   the manifest's `green` list, visible in review. Never format or touch a
   file after sealing it; commit the test files and `brine.seals.json` together.
6. Retiring a test whose example left the spec: remove the test (or the whole
   file and `brine seal --remove <file>`), then re-seal the file.

## Report back

- Files written and sealed, and the example IDs each covers.
- For each case: red (fails on its Then, with the one-line reason) or
  green (sealed with `--allow-green`, and why the behavior already exists).
- **Questions**: any example you couldn't test without guessing, quoting the
  step and saying what's ambiguous. Don't guess, and don't write a weaker test
  to get around it.
