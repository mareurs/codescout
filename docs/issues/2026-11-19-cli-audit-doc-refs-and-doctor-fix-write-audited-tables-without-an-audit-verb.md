---
id: dc9264faa2ac6fc7
kind: bug
status: open
title: CLI `audit-doc-refs` and `doctor --fix` write audited tables without an audit verb
owners:
- marius
tags:
- cluster/declared-not-wired
opened: 2026-11-19
severity: low
unverified: 'doctor --fix was read, not run: the DELETE paths of run_fix were not executed against a scratch catalog. audit-doc-refs was run (see Evidence).'
---

# BUG: CLI `audit-doc-refs` and `doctor --fix` write audited tables without an audit verb

## Summary

Over MCP, `Librarian::call` stamps `librarian.<action>` into `audit_ctx` before it dispatches. The CLI commands `codescout audit-doc-refs` and `codescout doctor --fix` call the tool functions directly, set no stamp, and write to audited tables. Their audit rows carry `verb` NULL. This is the same gap that `docs/issues/2026-11-17-cli-doc-verbs-skip-the-audit-verb-stamp-that-the-mcp-doc-tool-sets.md` closed for the `doc` write verbs.

## Class fit

Declared-not-wired: the audit trail declares a `verb` column for every catalog write, and the MCP path fills it, but these two CLI write paths were never connected to the stamp.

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

- `docs/issues/2026-11-17-cli-doc-verbs-skip-the-audit-verb-stamp-that-the-mcp-doc-tool-sets.md`
