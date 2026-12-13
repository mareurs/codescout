---
kind: entry
status: open
title: An MCP tool call with an argument the tool does not have runs as if it were absent, and says nothing
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
severity: med
status_since: 2026-12-13
anchors:
- src/tools/core/types.rs#Tool/call_content sha256:8bf98fb355b45ec7f000b594e78850f74a64584d5f61ee275f1f31c655794820
---

## Summary

An MCP tool call with a top-level argument that the tool does not have runs as if the argument were absent, and the response says nothing. An agent that misspells a parameter, or sends one from another harness, gets a result it did not ask for, and it reads as success. IRON LAW 6 asks the opposite: "Do what the agent meant, and say in one line what you understood."

## Symptom

Two calls on 2026-12-13, through Claude Code:

- `tree(path="docs/boxes/context-engineering", limit=2, bogus_key=1)` returned the listing, with no notice.
- `get_guide(bogus_key=1)` returned the topic list, with no notice, although its schema declares `"additionalProperties": false` (`src/tools/guide.rs:130`).

## Reproduction

HEAD `6006f770d59a49491173d3fccc376bf253b175dc`. Call any codescout MCP tool with an extra key, e.g. `tree(path=".", bogus_key=1)`. Expected: a one-line note under `corrections` that names the key and says it was not applied. Got: the normal result only.

## Root cause

`Tool::call_content` normalises only the declared aliases (`src/tools/core/types.rs:1629`, `normalize_params` with the tool's `param_aliases`), then each tool reads the keys it knows with `input.get(..)`. A grep of `src/tools/core/types.rs` for `["properties"]` found no comparison of the argument keys with `input_schema()`. `call_tool_inner` (`src/server.rs:1870`) was not read in full; this report does not establish that it never compares them.

Some keys are refused or noted one by one: `grep` `output_mode` (`src/tools/grep.rs:878`), `run_command` `timeout` (`src/tools/run_command/mod.rs:221`), `detail_level` on `search_by_description` and `references`, `memory` `project`. The librarian `doc` refuses an unknown key by name (`src/librarian/tools/augment.rs:7`). Those are per-key patches; there is no generic check.

## Evidence

- ADR [[2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and]]: "Not covered: absent input …, an unknown field". So no decision covers the silent drop.
- The same class at the `doc` tool, fixed for `dry_run` only: `docs/issues/archive/2026-11-09-doc-drops-undeclared-top-level-keys-so-update-with-dry-run-performs-the-write.md` ("Other undeclared top-level keys are still dropped … Option 2 … is not done and not ruled out").
- Cluster `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`.
- The Claude pattern this breaks: [[2026-12-13-when-the-server-drops-unknown-keys-the-agent-is-told-to]].

## Fix

Not designed. Constraints found while filing:

- A refusal is the wrong shape. The companion injects routing keys that `call_tool_inner` strips (`session_key::PRINCIPAL_ARG_KEY`), and the hook deploys before the server restarts, so a strict refusal could break every unreconnected session ([[knowledge-log-context-injection-session-log:F-4]], [[knowledge-log-context-injection-session-log:F-5]]).
- A note fits the ADR above: after the strip and the alias repair, compare the remaining top-level keys with `input_schema()["properties"]`, and add each unknown key to `corrections` with "not a parameter of <tool> — not applied", in the shape `correction_notice` already uses.
- `json!("ok")` write tools need the promotion to an object that `annotate_write_path` does, or the note is lost (see the ADR, 2026-09-10 paragraph).

## Tests added

None yet.

## Resume

Read `call_tool_inner` (`src/server.rs:1870`) to confirm no schema check exists there, then write the failing test: `tree` with `bogus_key` must return a `corrections` note naming `bogus_key`.
