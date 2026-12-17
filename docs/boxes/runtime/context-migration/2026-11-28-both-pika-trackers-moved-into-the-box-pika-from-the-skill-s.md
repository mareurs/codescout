---
kind: entry
status: promoted
title: Both Pika trackers moved into the box pika from the skill's migration part, with apply needing no cutover export
closed: 2026-12-17
created: 2026-11-28
entry_kind: win
log:
- '2026-11-28 open created codescout:9d8e9cfc-218b-433f-bfe5-3d547c06d7c4'
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Result:** 2026-11-28, both Pika trackers (U-N 29 entries, H-N 16 entries) moved into the box `pika` in one worktree, from the migration part that the skill `codescout-pika` carries. Order: ignore line (already there), `box new` from the skill template, inventory, one mapping per tracker, user approval of one screen, `apply`, `check`, review, commit by the names in `apply.json`, landed with `git merge --ff-only`.

**What worked:** `apply` ran with no `cutover export`, because the identity cutover was already committed at `HEAD`, so the 1000-file export and its two guards never came up. All 4 commit guards passed without `--no-verify`. The mapping was generated from the inventory by a short script (status words, sections, code mentions), so no record text was retyped.

**Cost:** about 25 calls for both trackers. The reads that took judgment were the 3 `mitigated` records and the one `not shipped` record ([[2026-05-17-deny-piped-run-command-warn-first:H-1]]).

**Repeat it:** read the status words of the inventory and decide by the record text only for the words the status table does not settle. See `buddy/skills/codescout-pika/references/migration.md`.

## Closed

Swept 2026-12-17. Carried into claude-plugins buddy/skills/codescout-pika/references/migration.md; both pika trackers are gone from docs/trackers and the box codescout/pika exists.

**Promoted to:** `buddy/skills/codescout-pika/references/migration.md` in the claude-plugins repository
