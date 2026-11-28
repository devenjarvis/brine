# Brine notes template

Add this to the repo's `CLAUDE.md`, filled in. Keep the heading: the Brine
skills and agents look for it. Delete the examples in angle brackets.

```markdown
## Brine

Rules the app follows live in `specs/**/*.feature` (valid Gherkin, read
strictly by Brine), each with examples that tests check. **To change behavior,
use `/brine:spec`**: it edits the spec with the person first, then the
`brine:tester` agent writes tests from the spec alone and the `brine:coder`
agent implements. Copy, visual and refactor work needs no spec.

- Mode: solo  <!-- or team: unanswered questions are marked assumed, with an owner -->
- Generate: `<npm run spec:gen>` (commit the generated module with the spec; never edit it by hand)
- Spec tests: `<npm run spec:test>` (every spec test, through `brine run`)
- Gate: `<npm run spec:gate>`
- Repo checks: `<npm run verify>`
- Format test files: `<npx prettier --write <files>>`
- CI gates with the base branch's manifest and config: <yes, .github/workflows/spec.yml | no>
- Protected (only the tester touches tests; nobody else edits these): `specs/**`,
  generated modules, `brine.toml`, `brine.seals.json`, sealed test files<, vendored SDK path>

### Layers

- `<api>`: `<workers/api/src/routes/<feature>.spec.test.ts>`, using `<setup() and troopFixture() from ../test/harness>`
- `<unit>`: `<next to the module, calling the pure function>`
- `<ui>`: `<<Component>.spec.svelte.test.ts next to the component, with Testing Library>`

### The tester may read

Besides the spec, generated modules and other spec tests:

- Test helpers and fixtures: `<workers/api/src/test/**, src/lib/test-utils/**>`
- Contracts: `<shared/src/api.ts (request/response schemas), shared/src/domain.ts (types)>`,
  a component's props and the visible labels a person would use to find things.
```
