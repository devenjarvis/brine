---
name: spec
description: Change how the app behaves, spec first, in one interactive session and one PR. Use for any feature or behavior change in a repo with Brine specs (brine.toml), or when asked to /spec something. It edits the Brine spec with the person, asks the questions that matter, then has a tester agent write tests and a coder agent make them pass.
---

# /brine:spec: one change, one session, one PR

You run the whole loop for a behavior change. The person is Product and QA
for the length of this session (or brings them in; see "Solo or team"). You
write the spec with them, the **`brine:tester`** agent writes the tests from
the spec alone, the **`brine:coder`** agent makes them pass, and you open one PR.

Before starting, find the repo's **Brine notes** (the `## Brine` section of
`CLAUDE.md`): its commands, layers, mode and protected files. Where this skill
says "the spec tests" or "the repo checks", it means the commands named there.
If the repo has no notes or no `brine.toml`, run the `brine:setup` skill first.

## 0. Is this a spec change?

Lead with the spec when the change alters what the app does: a rule, a limit,
who may do something, what a user sees as an outcome. Don't when it changes
no rule: copy or visual tweaks, refactors, performance, a spike. Say which in
one line and go on (or hand back to ordinary work).

Bug where the spec is already right (a test exists, or should): skip to step 5
with that example's ID. Bug where the spec says nothing: it's a spec change.

## 1. Understand the change

Get the change in one sentence from the person ("Leaders can stop parents
changing a pickup X hours before it"). Then read, silently:

- `brine show --rules` and the spec file(s) it touches (`specs/**/*.feature`).
- The code that implements the rules it touches, enough to know today's
  behavior. You may read code; the tester may not.

## 2. Draft the spec in place

Edit the `.feature` file directly on the branch; the PR diff is the delta.
It stays valid Gherkin, and `brine lint` reads it strictly:

- New behavior is a new `Rule: Rn ...` after the rules it builds on, or a change
  to an existing rule's wording. Keep each rule followed by its own examples.
- Tag new examples with their layers only (`@api`, then `Example: Title`);
  `brine fmt` adds the ID tag.
- Cover the boundaries as rows of a `Scenario Outline:`'s `Examples:` table
  (first column `row`): just before, exactly at, just after.
- Use the user's words in Thens ("refused", "pending", "sees ..."), never
  status codes or function names. Every outcome step carries a typed value the
  gate can check: `Then the booking is "pending"`, not `is pending`.
- Add `Not:` lines (under the `Rule:` line) for what the rule deliberately
  excludes, and `Always:` for invariants.
- Pick layers by where the behavior lives: business rules at `api` or `unit`,
  what a person sees at `ui`, `e2e` only for a critical journey. Only layers
  in `brine.toml` are allowed.
- No hedging words outside quotes (`should`, `may`, `TBD`, `correctly`): lint
  refuses them.

## 3. Ask the questions (this replaces the meeting)

Ask one question at a time with your question tool, each with 2-4 concrete
answers and your recommendation first ("(Recommended)"). Ask only what the
code and the person's sentence don't settle. Always check these, even when
the person is in a hurry: they are where real mistakes hide.

1. **Boundaries.** Exactly at the limit: allowed or not? Zero? Empty? The maximum?
2. **Existing data.** What do records created before this change get? A
   default that changes behavior on deploy (locking everyone out, emailing
   everyone) is the classic miss.
3. **Who it applies to.** Roles, the public side vs signed-in users,
   automated paths (workers, emails, feeds, jobs).
4. **Other rules.** Does it conflict with or modify an existing rule? Quote the
   rule and say which wins.
5. **What the person sees** when it says no: the exact message, and what they
   can do instead.
6. **Concurrency** when two people can act at once (capacity, counters).

Fold each answer into the spec as an example row, a `Not:` line or rule
wording right away. Keep a running list of decisions (question, answer, who
answered) for the PR description. Questions never go in the spec.

## 4. Check and approve the spec

```bash
brine fmt && brine lint
```

then the repo's generate command (`brine gen ts` or `brine gen rust`). Fix
lint errors yourself. Show the person the spec diff and the new IDs, and get a
yes. Then commit just the spec and its generated module:

```
spec(PICK): parents can't change a pickup after its change cutoff
```

## 5. Tests (tester agent)

Launch the `brine:tester` agent with the example IDs to cover (new and
changed), and nothing about the implementation or how you'd build it. It
works from `brine checklist`, the spec and the test helpers the notes allow,
writes and seals the tests, and reports back.

- If it reports a question (an ambiguous example), answer it with the person,
  update the spec (back to step 4), and send the tester the regenerated IDs.
- The tester runs the spec tests red before any code changes and seals from
  that run, so `brine.seals.json` records that each new example's test failed.
  Check its report: a red case failed for the right reason (on its Then, not a
  typo or import error); a green one (sealed with `--allow-green`) is behavior
  the app already has, and the report says why.
  Commit the tests with `brine.seals.json`: `test(PICK): ...`.

## 6. Code (coder agent)

Launch the `brine:coder` agent with the gate output and the example IDs. It
follows the repo's own conventions and must not touch the protected files.

If it reports that a test looks wrong:
- the example is ambiguous: ask the person, update the spec, regenerate (tester);
- the test misreads a clear example: the tester rewrites and reseals it;
- the example is right: tell the coder to keep going.
The coder never settles it by changing a test.

## 7. Verify

- The spec tests, then `brine gate`: green for every example, not just the
  ones you touched.
- The repo checks pass.

## 8. One PR

Branch name and IDs carry the ticket key when there is one (`CM-142-change-cutoff`).
Commits in order: spec, tests, code. The description:

```markdown
## What changes
<one or two sentences in the user's words>

## Spec
Rules: R9 (new), R8 (reworded). Examples: PICK-CUTOFF-001..006.

## Decisions
| Question | Answer | Who |
| --- | --- | --- |
| Exactly at the cutoff? | Closed | <person> |

## Gate
<the `brine gate` lines for these IDs>
```

If CI gates with the base branch's manifest (the notes say), a PR with new or
re-sealed tests changes `brine.seals.json`, so the gate fails until a code
owner of the manifest approves the PR's head commit. That is the tester's
sign-off: say so in the description so the reviewer looks at the manifest diff.

## Solo or team

The mode is in the notes (`solo` when they don't say).

- **solo**: the person answers everything; there is no separate spec review.
- **team**: when the person can't answer a question (it belongs to Product,
  QA, Design), take your recommended answer, mark it `assumed (needs: product)`
  in the Decisions table, and keep going. Open the PR as a draft right after
  step 4 so the owners can review the spec commit while the agents work.
  The PR is ready for merge only when every assumed answer is confirmed in a
  PR comment by its owner and CODEOWNERS on `specs/` have approved. If an
  owner changes an answer, update the spec and rerun from step 5 for the
  affected IDs.
