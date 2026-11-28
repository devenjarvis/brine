# Brine plugin for Claude Code

Spec-first behavior changes for repos that use [Brine](../README.md): one
session, one PR. A person agrees on the rules, a tester agent writes tests
from the spec alone, a coder agent makes them pass.

## Install

```
/plugin marketplace add devenjarvis/brine
/plugin install brine@brine
```

To give everyone who opens a repo the plugin, add this to the repo's
`.claude/settings.json` (`/brine:setup` offers to):

```json
{
  "extraKnownMarketplaces": {
    "brine": { "source": { "source": "github", "repo": "devenjarvis/brine" } }
  },
  "enabledPlugins": { "brine@brine": true }
}
```

## What's inside

| | Name | Does |
| --- | --- | --- |
| Skill | `/brine:spec` | The whole loop for a behavior change: draft the spec with the person, ask the questions that matter, then the tester and the coder, then one PR. |
| Skill | `/brine:tester` | How to write, pin, run red and seal spec tests with Brine's SDKs (`brine-test` for Vitest and Rust, `brine` for Go), from the spec alone. |
| Skill | `/brine:setup` | Adopt Brine in a repo: CLI, `brine.toml`, SDK, scripts, the Brine notes, CI and the plugin setting. |
| Agent | `brine:tester` | Writes and seals tests for the IDs it's given, never reading the implementation. |
| Agent | `brine:coder` | Makes the gate pass without touching the spec, config, manifest or sealed tests. |

## Brine notes

The skills and agents are the same in every repo. What differs (the commands
that run spec tests, where each layer's tests go, what the tester may read,
solo or team mode) goes in a `## Brine` section of the repo's `CLAUDE.md`,
since `brine.toml` refuses keys it doesn't know. The template is
[`skills/setup/brine-notes.md`](skills/setup/brine-notes.md).

## Developing

```
claude plugin validate .
claude --plugin-dir plugin     # try it from a checkout
```
