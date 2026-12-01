---
id: a90527442fa36089
kind: bug
status: fixed
title: CLI `doc` verbs skip the audit-verb stamp that the MCP `doc` tool sets
tags:
- cluster/declared-not-wired
claimed_by: 4bbde027-1431-49b4-b1f0-30a54064c53c
closed: 2026-11-19
opened: 2026-11-17
owner: marius
severity: low
unverified: 'Not addressed by this fix and not checked: the CLI verbs still skip `name_the_target` and, probably, `resolve_doc_refs` (a `[[key]]` in place of an id). Both were read in Artifact::call, not run on the CLI.'
---

# BUG: CLI `doc` verbs skip the audit-verb stamp that the MCP `doc` tool sets

## Summary

The MCP `doc` tool stamps `doc.<action>` on the catalog connection before it dispatches an action. The CLI verbs `codescout doc create`, `update`, `move` and `link` call the action functions directly and set no stamp. Only `codescout doc augment` sets one.

## Class fit

Declared-not-wired: the audit trail declares a `verb` column for every catalog write, and the MCP path fills it, but the CLI write path was never connected to the stamp. It differs from the other members of the class because one sibling on the same path (`doc augment`) is wired, so the gap is partial and easy to miss.

## Symptom (Effect)

Expected, not observed: an audit row written by `codescout doc create` carries no verb, or the verb of an earlier call on that connection. The note of `librarian(action="audit_log")` says the verb is "last dispatched verb on the writing connection". A CLI process opens a fresh connection, so the value should be NULL.

## Reproduction

Not run. Proposed: in a scratch project, run `codescout doc create --kind note --title t --rel-path docs/t.md`, then `librarian(action="audit_log", tbl="artifact", limit=5)` and read the `verb` of the newest row.

## Environment

`experiments` at `94739f0fe`, read on 2026-11-17.

## Root cause

- `Artifact::call` (`src/librarian/tools/artifact.rs:537`) calls `set_audit_verb(&format!("doc.{action}"))` and then dispatches.
- `run_create` (`src/cli/doc.rs:497`) calls `crate::librarian::tools::create::call` directly, below `Artifact::call`.
- A grep for `set_audit_verb(` in `src/` finds three callers outside tests: `Artifact::call`, `Librarian::call` and `src/cli/doc_augment.rs:128`. No other CLI verb has one.

The same bypass means that a CLI write does not pass `name_the_target`. `refuse_dry_run` is not relevant on the CLI: `clap` refuses an unknown flag.

## Evidence

The grep above, and the two function bodies, read on 2026-11-17. I read `run_create` only. That `run_update`, `run_move` and `run_link` have the same shape rests on the grep (no `set_audit_verb` in `src/cli/doc.rs`), not on a read of each body.

## Hypotheses tried

N/A. Found while writing a design, not while debugging.

## Fix

Candidate 1, as built: each CLI write verb (`create`, `update`, `move`, `link`, and `event create`, which had the same gap) goes through a `*_call` seam in `src/cli/doc.rs` and `src/cli/doc_event.rs`. The seam calls `stamp_audit_verb(ctx, "<action>")` (`doc.<action>`, the string `Artifact::call` stamps) after the write lock and before the tool function. `doc augment` already stamped (`src/cli/doc_augment.rs:128`) and is unchanged.

Not part of this fix: the same unstamped write in `codescout audit-doc-refs` and `codescout doctor --fix` (bug `35ab0f823d8b8d60`), and the CLI skipping `name_the_target` and key resolution (see `unverified`).

## Fix provenance

- **SHA:** `1cd40e1ce` (`experiments`)
- **patch-id:** `e1b9beed7b73`
- **SHA:** `8555991d3` (`experiments`)
- **patch-id:** `1d78518d791d`
- **SHA:** `e3f007079` (`experiments`)
- **patch-id:** `1d72e317726e`

The merge `c4743208b` carried them into `experiments`; it is not cited (a merge has no usable patch-id).

## Tests added

- `src/cli/doc.rs` `tests`: `create_stamps_the_same_audit_verb_as_the_mcp_path`, `update_…`, `move_…`, `link_…` and `every_action_the_cli_stamps_is_a_doc_action` (ties the five action names to the MCP `action` enum).
- `src/cli/doc_event.rs` `tests`: `event_create_stamps_the_same_audit_verb_as_the_mcp_path`.
- `tests/cli_doc_audit_verb.rs`: `every_cli_doc_write_verb_leaves_its_doc_action_in_the_audit_trail` runs the real binary and reads `catalog_audit` (this also covers `move` and `link`, which were not reproduced before).

Each unit test asserts the verb is NULL before the call, then the exact `doc.<action>`. Red before the stamp: all five failed with `left: None`. Mutation probes: 14, all KILLED (stamp deleted per verb, verb spelled wrong, prefix dropped, `run_*` bypassing its seam, stamp placed after the write).

## Workarounds

None needed for correctness. A reader of the audit log can tell a CLI write by its actor, if the actor is set (not checked).

## Resume

N/A. Fixed. Open follow-ups are separate bugs: `35ab0f823d8b8d60` (`audit-doc-refs`, `doctor --fix`).

## References

- `docs/superpowers/specs/2026-11-17-python-script-runner-design.md` (§ 5, and the builder check that raised this).
