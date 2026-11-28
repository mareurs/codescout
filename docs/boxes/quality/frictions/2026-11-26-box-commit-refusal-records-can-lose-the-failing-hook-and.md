---
kind: entry
status: fixed-verified
title: Box commit refusal records can lose the failing hook and repair details
closed: 2026-11-28
created: 2026-11-26
entry_kind: friction
fr: FR-18
friction_kind: misleading-output
log:
- '2026-11-26 inbox created codescout:anonymous'
- '2026-11-26 inbox -> open codescout:anonymous'
- '2026-11-26 edited:fr codescout:anonymous'
- '2026-11-28 open -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: low
status_since: 2026-11-28
tool: usage.db call:box
---

## FR-18 — Box commit refusal records can lose the failing hook and repair details

**Observed:** A `call:box` row can record exit 1 and a list of successful Git hooks while cutting the refusal that explains what to repair. In this investigation the six `open-issue-work-queue` adds were initially attributed to the pathspec check because the receipt opened with its label. Reading the hook statuses showed that it passed. Five records in that group reach the `dead-artifact-ids` refusal and stop inside the path, before the cited IDs. The other ends at the next hook label.

`src/cli/boxes/run_verb.rs` hands the commit-step reason to the recorder. `src/usage/door.rs` (`run_result`) flattens whitespace and takes the first 400 characters, so a long successful-hook preamble consumes the receipt ahead of the failing hook. The CLI's separate output can still carry the full diagnostic. Preserve the failing hook and its actionable detail in the bounded record, or mark the captured reason as partial. [[2026-11-10-usage-db-cannot-show-what-the-agent-saw|FR-3]] tracks broader telemetry visibility; this sample concerns the box commit-reason field.

**Re-checked 2026-11-26 on HEAD 40f444b61:** commit `16704e431` ("Resolve [[2026-11-26-keyless-box-show-directs-callers-to-the-root-ledger-for-an:FR-17]] and FR-18") added `regression_box_receipt_keeps_a_failing_commit_hook_past_passing_checks` (`tests/cli_box.rs`): a pre-commit hook prints 10 passing checks, then a failing `dead-artifact-ids` hook; the test asserts that the recorded `error_msg` keeps `fix reference missing-id-123` and omits `Unrelated check 0`. It passes (1 passed, 0 failed). Not re-measured: the 11 refusals of the corpus below were not replayed, so the 413-character cut is not shown gone on a real refusal. Status stays `open` until `scripts/friction-probe.py` re-measures.

**Query:** On `.codescout/usage.db`:

```sql
SELECT id, cc_session_id, length(error_msg), error_msg
FROM tool_calls
WHERE called_at >= '2026-11-18 10:11:56'
  AND called_at <  '2026-11-26 00:39:00'
  AND tool_name = 'call:box'
  AND outcome = 'error'
  AND error_msg LIKE 'exit code 1: not committed: git commit refused:%'
ORDER BY id;
```

For each sample row, inspected the next rows where `cc_session_id` was the same and `id` was greater, ordered by `id`. These are recorded neighbors; the first later success need not repair the same entry.

**Window:** 2026-11-18 10:11:56 inclusive through 2026-11-26 00:39:00 exclusive, UTC.

**Corpus:** 101,313 rows in the pinned snapshot, including 3,808 raw `call:box` rows. Eleven box commit refusals matched the query. All eleven stored exactly 413 characters, including the 13-character `exit code 1: ` prefix. The six queue adds account for six of those eleven.

**Recovery sample:**

- Row 418073 ends in a hook label. Rows 418074 and 418075 ran `run_command` successfully; the receipt cannot establish which hook failed or whether those commands repaired it.
- Row 418550 reaches the dead-artifact refusal but cuts its path and IDs. Next rows 418551 and 418552 ran `run_command` and `edit_file` successfully.
- Row 419688 cuts the dead-artifact refusal in a path. Next rows 419689 and 419691 were a successful `box add` and `box list`; an add to a different entry cannot establish recovery.
- Row 463744 ends in the next hook label after earlier hooks passed. Rows 463747 and 463748 ran `run_command` successfully; this reason alone cannot identify a remedy.
- Row 463784 names the dead-artifact hook and stops in a path. Rows 463785 and 463791 both ran `run_command` successfully.
- Row 463932 again cuts the dead-artifact refusal. Rows 463937 and 463938 ran `run_command` successfully. The record gives the failing class but leaves out the offending IDs.

## Closed

Fixed in 16704e431: box_result (src/cli/boxes/mod.rs:1060-1090) drops passing hook lines before the 400-char cap, and regression_box_receipt_keeps_a_failing_commit_hook_past_passing_checks (tests/cli_box.rs) pins it.
