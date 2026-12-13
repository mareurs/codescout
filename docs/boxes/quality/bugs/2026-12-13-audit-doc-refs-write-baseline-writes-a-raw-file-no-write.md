---
kind: entry
status: open
title: 'audit_doc_refs --write-baseline writes a raw file: no write door, no write lock, classed a read'
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
severity: low
status_since: 2026-12-13
---

## Summary
`audit_doc_refs` with `write_baseline: true` wrote its baseline file with `std::fs::write(repo_root.join(baseline), ...)`. The read of the same file went through the read door. The write had none of the write door's refusals, and the call was classed a read by `librarian_call_is_write`, so it took no project write lock and ignored the "file writes are disabled" refusal. The `codescout audit-doc-refs` command took no lock either.

## Reproduction (run 2026-12-13, on HEAD before the fix)
New unit tests in `src/librarian/tools/audit_doc_refs/mod.rs` against an opted-in checkout:
- baseline `../<name>`: the call succeeded and wrote `<name>` outside the project (the test's cleanup guard removed it).
- baseline `out/base.txt` with `out` a directory link to another directory: wrote through the link.
- baseline `base.txt` that is a link to `target.txt`: wrote through the link and replaced the target's bytes.
- `librarian_call_is_write("librarian", {action: audit_doc_refs, write_baseline: true})` was false.

## Root cause
The tool kept `std::fs::write` where every other librarian writer calls `util::write_catalogued_file`, and `audit_doc_refs` sat in the unconditional reads of the classifier because its tracker writer had been the only write and was removed (8596e56be, aeaed7256).

## Found by
Checking the one non-test file write left in `audit_doc_refs/mod.rs` while closing `2026-11-26-internal-callers-of-the-typed-writers-take-no-checkout-lock`.

## Not established
Whether the MCP `librarian` tool passes `baseline` and `write_baseline` through: its input schema does not list them. The CLI does. The fix covers both.
