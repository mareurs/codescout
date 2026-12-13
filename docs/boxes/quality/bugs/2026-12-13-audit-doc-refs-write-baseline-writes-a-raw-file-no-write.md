---
kind: entry
status: fixed
title: 'audit_doc_refs --write-baseline writes a raw file: no write door, no write lock, classed a read'
closed: 2026-12-13
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
- '2026-12-13 open -> landed codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
- '2026-12-13 landed -> fixed codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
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

## Fix provenance

- **SHA:** `91b39e32b286fff6526fea0d77ac0ac1104313f9` (`experiments`)
- **patch-id:** `641646bead96b0102142b09e124c32b6f7f6a1d3`

## Closed

Fixed in 91b39e32b (patch-id 641646bead96), verified on this tree 2026-12-13.
- The baseline is written with `util::write_catalogued_file`: a `..` path, a path behind a directory link out of the project and a link leaf are refused, and the replace is atomic.
- `librarian_call_is_write` treats `audit_doc_refs` as a write when `write_baseline` is true; other calls stay reads, so the write lock and the writes-off refusal apply.
- `codescout audit-doc-refs` takes the project write lock for `--write-baseline` only (`cli::audit_doc_refs::lock_for`).
Pinned by `a_baseline_path_that_leaves_the_project_is_refused`, `a_baseline_path_behind_a_link_out_of_the_project_is_refused`, `a_baseline_that_is_a_link_is_refused_and_its_target_is_kept`, `writing_a_baseline_is_a_write_and_the_audit_without_it_is_a_read` and `audit_doc_refs_takes_the_lock_only_to_write_a_baseline`; the first four were red before the fix, and the lock test goes red when `lock_for` never takes the lock. The in-project write is pinned by `a_baseline_is_written_inside_the_project_and_read_back`. Gate: FMT, CLIPPY, DEFAULT green; the lean lane was red once on six unknown-key tests that a peer session was editing, and green on a rerun except `native_codex_root_is_recorded_for_a_refused_pin`, which the open bug 2026-11-22-tests-that-read-a-usage-db-row-after-a-refused-call-fail names and which passes 8 of 8 alone.
Not established: whether the MCP `librarian` tool passes `baseline` and `write_baseline` (its schema does not list them); the fix covers both paths.
