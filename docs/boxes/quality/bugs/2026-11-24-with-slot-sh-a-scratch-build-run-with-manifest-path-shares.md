---
kind: entry
status: fixed
title: 'with-slot.sh: a scratch build run with --manifest-path shares the slot with the real tree, and the next real run executes the scratch binary'
closed: 2026-11-28
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:be5c3984-2bd4-45c8-897a-3b17ba6e951e'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** A scratch build started with `scripts/with-slot.sh cargo test --manifest-path <scratch>/Cargo.toml` from the repository directory records the real checkout as the slot's lessee. The slot is not evicted, and a later real run in the same slot can execute the scratch build.

**Symptom:** 2026-11-12, a 20-iteration `cargo nextest run --workspace --no-fail-fast --stress-count 20` on the real tree (`d516da4cb` plus an uncommitted test-helper change) failed 16 tests in all 20 iterations, the same 16 each time, after 25 minutes of whole-suite load. `document_symbols_reflects_a_write_made_outside_codescout` failed with its stale-view message (4 against 7), the signature of the mutant built from the scratch copy. `every_tracked_issue_file_parses_with_the_catalog_reader` failed with `git ls-files failed: not a git repository (… /home/marius/.cache)`, because a test binary bakes in its `CARGO_MANIFEST_DIR` and the scratch copy is not a git tree. The run had 9762 tests, the real tree 9776.

**Reproduction:** Not re-run. Steps: (1) edit real source files; (2) from the repository directory run `scripts/with-slot.sh cargo test --manifest-path <scratch-copy>/Cargo.toml …`; (3) in the same slot run the real tree's tests and compare the test count with the real tree's.

**Root cause:** `scripts/slot-pool.sh` `slot_evict_foreign_members` (line 588) removes a slot's compiled workspace units only when the slot was last leased for a different checkout, taken from the working directory's git root. The scratch build runs from the repository directory, so the lessee record names the real checkout and nothing is evicted. Cargo then judges the scratch-built crate fresh, because no real source file is newer than its dep-info. `grep -c -i manifest scripts/with-slot.sh` returns 0 on 5343ff14c: nothing looks at `--manifest-path`. Not re-measured: why cargo judged the crate fresh, beyond the script's own comment (measured 2026-10-17).

**Evidence:** [[bug-fix-session-log:F-238]]. Before reading a long run, check that its test count equals the real tree's and that a test that reads the git repository passes.

**Fix:** `scripts/with-slot.sh` refuses or warns when `--manifest-path` names a manifest outside the checkout of the working directory. Not built. Workaround: run a scratch build from inside the scratch directory, or `cargo clean -p codescout` inside the lease before the real run.

**Tests added:** none.

**Resume:** Add the `--manifest-path` check in `scripts/with-slot.sh` and a case in the slot-pool tests.

## Closed

Fixed in 8a26850a5 (patch-id dc0ef7a26070) on experiments, reviewed by an Opus reviewer and green in the gate: Both items are fixed in one commit. The disk-gate entry is fixed only for its gap 4, the reclaim-order test. Gaps 1 to 3 (burst reclaim at release, wait instead of exit 2, df floor) need an operator decision and are untouched, so that entry should stay open. For the with-slot.sh entry, with-slot.sh 
