---
id: a90527442fa36089
kind: bug
status: taken
title: CLI `doc` verbs skip the audit-verb stamp that the MCP `doc` tool sets
tags:
- cluster/declared-not-wired
claimed_by: 4bbde027-1431-49b4-b1f0-30a54064c53c
opened: 2026-11-17
owner: marius
severity: low
unverified: move and link were not run; the same bypass is inferred from the grep. create and update were run on 2026-11-19 (see Resume).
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

Not started. Two candidates:

1. Each CLI verb calls `set_audit_verb` as `doc_augment.rs` does.
2. The CLI verbs dispatch through `Artifact::call`. The design `docs/superpowers/specs/2026-11-17-python-script-runner-design.md` adds a generic door (`codescout call doc`) that does this for scripts; the verbs could use the same path.

## Tests added

None. The bug is open.

## Workarounds

None needed for correctness. A reader of the audit log can tell a CLI write by its actor, if the actor is set (not checked).

## Resume

Run the reproduction first. If the verb is not NULL, close this as not a bug and say what set it.

2026-11-18, observed: the generic door (`codescout call doc`, used by `codescout py`) goes through `Artifact::call` and stamps the verb. Two `doc.create` calls from a `codescout py` script left two `catalog_audit` rows with `verb = doc.create` (isolated catalog, release build of `feat/script-runner-20261117`). The door is not affected. The `codescout doc <verb>` commands are still unchecked; the reproduction above has not been run.

2026-11-19, observed: the reproduction was run for `create` and `update`, in a scratch project with its own catalog (`LIBRARIAN_DB`), on the release binary built 2026-11-18 20:17. `codescout doc create --kind note --title t --rel-path docs/t.md --body x` and `codescout doc update <id> --status done` left `catalog_audit` rows with `verb` NULL (`artifact insert`, `artifact update`, `artifact update`; the table does not say which command wrote which of the first three). The same update through the door (`codescout call doc '{"action":"update",...}'`) left `doc.update`. So the bug is real for `create` and `update`: a CLI write carries no verb. `move` and `link` were not run. The fix is not started; candidate 1 has a precedent in `src/cli/doc_augment.rs:128`.

## References

- `docs/superpowers/specs/2026-11-17-python-script-runner-design.md` (§ 5, and the builder check that raised this).
