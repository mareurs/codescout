---
kind: entry
status: dropped
title: '`trackers inventory` and the skill do not see a params ledger: its rows live in the catalog only, and the Step 0.2 writer table lacks the skill that writes it'
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:49e636cc-40a1-4734-b0a8-38417b41be6c'
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (measured 2026-11-25 in claude-plugins, tracker `docs/trackers/prompt-hamsa-audit-log.md`):** the tracker is augmented (`entry_collection: audits`). `doc(get)` shows 24 rows in `augmentation.params.audits`. `codescout trackers inventory <source> --json` reports 6 records ([[2026-11-25-a-1-iron-law-1-over-absolute-forbids-read-file-for-imports:A-1]] to [[2026-11-25-a-6-incentive-value-framing-for-adherence-is-untestable:A-6]], all `no_row`) and a `.sidecar` with a path and a prompt. It reports no count of params rows, so the 24 rows are invisible to the move.

**Gaps in the skill (`codescout-companion/skills/migrating-trackers`):**
- `references/mapping.md` has no mapping key and no proposal-screen part for params rows.
- Step 0.3 sends the user to `cutover` only after an `apply` refusal. Nothing warns before Step 3 that a params ledger needs `cutover export` first.
- The Step 0.2 writer table lists two trackers. This tracker is written by the skill `buddy:prompt-hamsa` (`buddy/skills/prompt-hamsa/SKILL.md:52`), which the table does not name. The table is a hand-kept list, so any new writer is missing until someone adds it.

**Not known:** where `cutover export` writes params rows (file or body of the tracker) and whether `apply` then keeps them. I did not run it: `cutover plan` is blocked, see the entry on `cutover plan` and the -wal file of the old catalog.

**Expected:** `inventory` prints the count of catalog-only params rows per source. The skill tells the user, before the proposal screen, that such a tracker needs `cutover export` first. The writer check reads the installed skills instead of a table.

**To see it:** `doc(get, id=prompt-hamsa-audit-log)` in claude-plugins, then `codescout trackers inventory docs/trackers/prompt-hamsa-audit-log.md --json` and compare the row counts.

## Closed

Swept 2026-12-17. No params store remains in tracker_migration or in the skill; cutover is gone (E8-6, f2b415a9a).
