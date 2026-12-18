---
kind: entry
status: duplicate
title: '`trackers apply` refuses a record with no status unless `status_none` is set, even when `overrides` gives it a status'
closed: 2026-12-18
created: 2026-12-17
entry_kind: friction
log:
- '2026-12-17 inbox created codescout:post-release-d16'
- '2026-12-18 inbox -> duplicate codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: low
status_since: 2026-12-18
---

**What happened:** `codescout trackers apply` exited 1 with `{"refused": ["records with no status in docs/trackers/sp-opened-questions-registry.md need status_none: Q-2, Q-3, Q-4, Q-5, Q-6, Q-7"]}` and wrote nothing. The mapping had `status_source = "body_label"` and an `overrides."Q-N".status` for each of those six records. Their statuses were only in `params-entry` blocks, not in a `**Status:**` line, so the override was the right place for them. I added `status_none = "asked"`, the value all six already had through their overrides, and `apply` passed. The override did not count for this check.

**Where:** `src/librarian/tracker_migration/mapping.rs`, `source_problems`, lines 553-560. The test is `reads_status && !src.no_status.is_empty() && m.status_none.is_none()`. It does not look at `m.overrides`. The resolver does honour them: the comment of `status_of` in `plan.rs` (line 1265) gives the order as override, then the constant, then the raw value through `status_map`, then `status_none`. So the pre-check and the resolver disagree. The unit test `records_with_no_status_need_status_none` has no case with an override.

**What I did:** I added `status_none` with the same value as the overrides and said so to the user. It changed no entry, because every record in `no_status` had an override.

**Worth keeping:** A mapping can give every record its status through `overrides` and still must set `status_none`, which reads like a default for "the rest". Either remove the records that have an override status from `no_status` before the check, or let the refusal say that an override does not satisfy it. A test should cover a record with an override status and no `status_none`.

## Now

Still real on 2026-12-17 (code read, not run): `source_problems` in `src/librarian/tracker_migration/mapping.rs` (about line 555) tests `reads_status && !src.no_status.is_empty() && m.status_none.is_none()` and ignores `m.overrides`, while `status_of` in `plan.rs` honours `overrides.<n>.status` first. The test `records_with_no_status_need_status_none` has no override case. Fix site: drop the records that have an override status from `no_status` before the check.

**Promoted from:** [[2026-11-27-trackers-apply-refuses-a-record-with-no-status-unless-status]]

## Closed

Defect filed as quality/bugs 2026-12-18-trackers-apply-refuses-a-record-with-no-status-unless-status; the bug tracks the fix and its re-measure.
