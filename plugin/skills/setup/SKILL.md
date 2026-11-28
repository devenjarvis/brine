---
name: setup
description: Set up a repo for Brine behavior specs, or check an existing setup. Use when asked to set up or adopt Brine, when brine.toml is missing, or when the spec or tester skill finds no Brine notes in CLAUDE.md.
---

# Set up Brine in a repo

The other Brine skills and agents are generic. What is specific to a repo
(how its spec tests run, where each layer's tests live, what the tester may
read) lives in a short **Brine notes** section of the repo's `CLAUDE.md`,
because `brine.toml` refuses keys it doesn't know. Subagents read `CLAUDE.md`
too, so the tester and coder get the notes without being told.

Work through these in order, skipping what is already in place. Read the repo
first (package.json scripts, test configs, CI workflows, existing test helpers)
and ask the person only what the repo doesn't settle, one question at a time
with your recommendation first.

## 1. The CLI

`brine --version`. If it's missing: `cargo install brine-cli`, or a prebuilt
binary from https://github.com/devenjarvis/brine/releases (without Rust). Say
which version you used, and install the SDK at the same minor version.

## 2. `brine.toml`

If it's missing, write one: `specs`, one `[[layer]]` per place tests live
(narrowest globs first), and `[results]`. Start strict (every `require_*`
on, see the Brine README's "Configuration"): a new repo has no old tests to
excuse. Then `brine lint`.

## 3. The SDK and scripts

- TypeScript: `npm install -D brine-test` (it needs `vitest` 3 or later).
- Rust: `cargo add --dev brine-test` (tests write `use brine::...`).
- Go: `go get github.com/devenjarvis/brine/packages/brine`. `brine gen go`
  writes each spec's file into the Go package of the spec's directory
  (`specs/` -> `package specs`), so that directory must be inside the Go module
  whose tests import it (in a repo whose `go.mod` is not at the root, keep the
  specs under the module's directory).
- Add scripts for the commands the notes will name: generate (`brine gen ts`,
  `brine gen rust` or `brine gen go`), run the spec tests through `brine run`
  (`brine run -- npx vitest run`, `brine run -- cargo test`, or
  `brine run -- go test ./...`), lint and gate.
- Generated modules (`*.gen.ts`, `*.gen.rs`, `*.gen.go`) are committed and excluded from
  linters and formatters.

## 4. Brine notes in `CLAUDE.md`

Add the section from `brine-notes.md` (next to this file), filled in for this
repo. Every line must be true of the repo today: run each command once.

## 5. CI (offer, don't assume)

The gate only means something in CI if a PR can't change its own judge: build
`brine` and take `brine.seals.json`, `brine.toml` and CODEOWNERS from the
**base** branch, run the PR's tests through that binary, and gate on a fresh
runner. The Brine repo's own `.github/workflows/ci.yml` is the reference; a
project that only uses Brine can download a pinned release binary in
`trusted-brine` instead of building it (the Brine README shows how).
Offer to add it; it also needs CODEOWNERS on the manifest and branch
protection requiring the gate.

## 6. The plugin for the team

So everyone who opens the repo gets these skills, offer to add to the repo's
`.claude/settings.json`:

```json
{
  "extraKnownMarketplaces": {
    "brine": { "source": { "source": "github", "repo": "devenjarvis/brine" } }
  },
  "enabledPlugins": { "brine@brine": true }
}
```

Finish with what you set up, the commands you ran and their output, and
anything left for the person (secrets, branch protection).
