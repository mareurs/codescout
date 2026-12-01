---
kind: entry
status: fixed
title: CLI `audit-doc-refs` and `doctor --fix` write audited tables without an audit verb
closed: 2026-11-28
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: low
status_since: 2026-11-28
unverified: 'doctor --fix was read, not run: the DELETE paths of run_fix were not executed against a scratch catalog. audit-doc-refs was run (see Evidence).'
---

## Summary

Over MCP, `Librarian::call` stamps `librarian.<action>` into `audit_ctx` before it dispatches. The CLI commands `codescout audit-doc-refs` and `codescout doctor --fix` call the tool functions directly, set no stamp, and write to audited tables. Their audit rows carry `verb` NULL. This is the same gap that `docs/issues/archive/2026-11-17-cli-doc-verbs-skip-the-audit-verb-stamp-that-the-mcp-doc-tool-sets.md` closed for the `doc` write verbs.

## Symptom (Effect)

An audit row written by `codescout audit-doc-refs` has `verb` NULL, where the MCP call leaves `librarian.audit_doc_refs`. A reader who queries the audit log by verb misses the CLI half of the operation.

## Reproduction

1. In a scratch project with its own catalog (`LIBRARIAN_DB`), run `codescout audit-doc-refs`.
2. Read `SELECT verb FROM catalog_audit` from that catalog.

Observed by the reviewer of the `doc` stamp fix on 2026-11-19: 5 audited rows (`artifact` insert and update, `artifact_augmentation` insert, update, update), all with `verb` NULL.

## Environment

`experiments` at `c4743208b`, 2026-11-19.

## Root cause

- `src/cli/audit_doc_refs.rs:108` calls `crate::librarian::tools::audit_doc_refs::call` directly. By default it writes: `ensure_default_tracker` calls `create::call` and `write_tracker_params` calls `augment::call` (`src/librarian/tools/audit_doc_refs/mod.rs`).
- `src/cli/doctor.rs:183` calls `crate::librarian::tools::doctor::call` directly. `run_fix` (`prune_missing`, `prune_dead_root`) runs `DELETE FROM artifact` and `DELETE FROM commits`; both tables are audited (`AUDITED_TABLES`, `src/librarian/catalog/audit/mod.rs`).
- The MCP path stamps `librarian.audit_doc_refs` and `librarian.doctor` at `src/librarian/tools/librarian.rs:155`.

## Evidence

The reviewer ran `audit-doc-refs` and read the rows. `doctor --fix` rests on a read of the code. Everything else under `src/cli/` was checked by the same reviewer: no other CLI path writes an audited table without a stamp.

## Hypotheses tried

N/A.

## Fix

Not started. Use the pattern of the `doc` fix: a seam per command that stamps `librarian.<action>` (the verb `Librarian::call` stamps) and then calls the tool, a unit test that asserts the exact verb with a NULL control, and one end-to-end test that reads `catalog_audit`. Careful: `audit_doc_refs::call` and `augment::call` are also called from inside other stamped calls, so the stamp must sit in the CLI seam, not inside the tool function (see the comment at `src/cli/doc_augment.rs:128`).

## Tests added

None. The bug is open.

## Workarounds

None needed for correctness.

## Resume

Reproduce `doctor --fix` first (scratch catalog with one artifact whose file is missing), to settle the `unverified` note. Then fix both with one seam each.

## References

- `docs/issues/archive/2026-11-17-cli-doc-verbs-skip-the-audit-verb-stamp-that-the-mcp-doc-tool-sets.md`

## Closed

Fixed in d1f014442 (patch-id fcb82bb57bcb), c9414d388 (patch-id a3f298d8af43) on experiments, reviewed by an Opus reviewer and green in the gate: New commit on top of 67500b6d2, not an amend. It addresses all three findings. (1) A new end-to-end test pins that the stamp lands before the audit writes. The test reads the tracker's artifact insert in catalog_audit and expects exactly one row with verb librarian.audit_doc_refs. I saw it fail with
