---
kind: entry
status: fixed
title: 'Two codescout CLI processes that start together can fail with opening librarian tool context: database is locked'
closed: 2026-11-28
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** Two `codescout` CLI processes that open the librarian catalog at the same moment can fail before any work, with `database is locked`. Seen once. Any agent that runs two CLI doc calls in parallel on one machine may be affected.

**Symptom:** `opening librarian tool context: database is locked` (reported verbatim by the E6b Task 9 implementer, `.worktrees/e6b-derived-writes-20261123/.superpowers/sdd/2026-11-23-artifact-identity-plan-e6-derived-writes/task-9-report.md`, concern 4).

**Reproduction:** Not reproduced on demand. Seen once in the RED run of the new two-process tests of `tests/cli_doc.rs` on branch `feat/e6b-derived-writes-20261123` (tree before `12e0d9761`), with the derived write gate disabled, when two CLI processes started at once. Not seen in 5 green runs of the same tests. experiments HEAD when filed: `cc62a6e98abe863e8a34c96864c421751c525794`.

**Root cause:** Not established. The context string comes from `open_ctx_with` (`src/cli/mod.rs:99`). Not yet checked: whether the catalog open path sets a SQLite busy timeout before its first statement (schema setup or migration), and whether that first statement takes a write lock.

**Evidence:** The one quoted line above; nothing else was captured.

**Fix:** Not started.

**Tests added:** None. A regression test would start N CLI processes against one scratch `LIBRARIAN_DB` at once and assert that none fails at catalog open.

**Reproduced 2026-11-26** (HEAD `8835b631c`, reproduction subagent): `scripts/with-slot.sh cargo nextest run --test cli_doc two_processes --stress-count 40` failed at iteration 8 in `two_processes_with_different_project_locks_never_share_an_entry_id`, `tests/cli_doc.rs:2096`: `b-0: {"ok":false,"error":"opening librarian tool context: database is locked: Error code 5: database is locked"...}`. A sibling of the original test, same error text.

**Resume:** Read the catalog open path under `open_ctx_with` for the busy timeout and the first write; then run the two-process `cli_doc` tests in a loop with a scratch `LIBRARIAN_DB` to measure the rate.

## Closed

Fixed in a4a37ffb5, 7c7c8d00b, 354ae6008 and b770e46bb on experiments (SHAs as rebased). Every SQLite opener switches to WAL through crate::sqlite_wal::switch_to_wal, which retries a busy file; a half-built fresh catalog is not read as a legacy one; the vectors sidecar open reads its version and table count in one snapshot. Measured: `cli_doc two_processes --stress-count 40` failed at iteration 8 before and passes 40 of 40 now; simultaneous_opens_of_a_fresh_vectors_sidecar_all_succeed failed in 5 of 5 runs (223 to 260 of 480 opens) before the snapshot change and passes 5 of 5 after it. The gate on the branch was green.
