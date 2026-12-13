---
kind: entry
status: fixed
title: An MCP tool call with an argument the tool does not have runs as if it were absent, and says nothing
anchors:
- src/tools/core/types.rs#Tool/call_content sha256:8bf98fb355b45ec7f000b594e78850f74a64584d5f61ee275f1f31c655794820
closed: 2026-12-13
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> fixed codescout:b3c513d3-1ef7-422e-b23c-a9365a090d3f'
severity: med
status_since: 2026-12-13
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

`Tool::call_content` normalised only the declared aliases (`normalize_params` with the tool's `param_aliases`), then each tool read the keys it knows with `input.get(..)`. Nothing compared the argument keys with `input_schema()`. Read at the bytes on 2026-12-13: `call_tool_inner` (`src/server.rs`) and `dispatch_tool_call` strip `ack`, the principal stamp and `workspace` and do no schema check either. Only the `librarian` tool had one (`undeclared_keys`, reported as `ignored_params`), and production registers neither `doc` nor `librarian` as an MCP tool.

Some keys were refused or noted one by one: `grep` `output_mode`, `run_command` `timeout`, `references` `detail_level`, `memory` `project`, and `doc` `dry_run`. Those are per-key patches; there was no generic check.

## Evidence

- ADR [[2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and]]: "Not covered: absent input …, an unknown field". So no decision covers the silent drop.
- The same class at the `doc` tool, fixed for `dry_run` only: `docs/issues/archive/2026-11-09-doc-drops-undeclared-top-level-keys-so-update-with-dry-run-performs-the-write.md` ("Other undeclared top-level keys are still dropped … Option 2 … is not done and not ruled out").
- Cluster `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`.
- The Claude pattern this breaks: [[2026-12-13-when-the-server-drops-unknown-keys-the-agent-is-told-to]].

## Fix

Commit `c967ee440`. `call_content` now runs `param_alias::undeclared_params` after the alias repair: the top-level keys that are not in `input_schema()["properties"]`, minus `workspace` and minus `Tool::accepted_undeclared_params()`, sorted. A schema with no `properties` object is skipped. The note is `'<key>' is not a parameter of <tool> — not applied.`, joined with the alias notice into one hint, and the keys go in `corrections.param_aliases.ignored`. It rides the existing `param_corrections` carrier, so the JSON, compact-text, buffered and error paths carry it. The call still runs: a note, not a refusal (the companion injects routing keys, see the session-log entries F-4 and F-5).

The recon scan found two keys that are read and not declared: `search_by_description` reads `include_archived` and `mode`. They are listed in that tool's `accepted_undeclared_params`.

## Tests added

- `src/tools/core/tests.rs`: `KeyEcho` fixture; the key is named on the JSON path, the compact-text path and a failed call; sorted order; `workspace`, a declared key and an accepted key say nothing; a schema with no `properties` says nothing; an alias and an unknown key share one hint.
- `src/server/schema_reads_tests.rs`: `tree(path=".", bogus_key=1)` through `call_tool_inner` (the reproduction); `search_by_description` with `include_archived` and `mode` is not named; every accepted key is read by served code and is not declared.

Red first: 6 of the 8 failed on the assertion before the fix. Mutation: with the `search_by_description` list emptied, its guard fails with the false note `'include_archived' is not a parameter of search_by_description — not applied.`

## Resume

Done. The open edge was measured on 2026-12-13 with a probe through `call_tool_inner`: for `grep` `output_mode` and `run_command` `timeout` the generic note ("not applied") was FALSE, because those tools apply the value under another name ("understood as mode=files", "Interpreted 5 as seconds"); for `references` `detail_level` and `memory` `project` it repeated the tool's own refusal. Fixed in `815136c23`: the four keys are listed in each tool's `accepted_undeclared_params`, and `a_tool_that_answers_a_key_by_name_does_not_get_the_generic_note_too` fails when the note returns. Rule for the next tool that answers a key by name: list the key there.

## Closed

Fixed in c967ee440: call_content names every top-level key that is not in the tool's schema ("not applied") in corrections.param_aliases.ignored and in the shared hint. The call still runs. Eight tests; a mutation of the search_by_description escape list fails its guard.
