---
kind: entry
status: done
title: trackers check blocks on a scripts folder in an existing collection
closed: 2026-12-17
created: 2026-11-28
entry_kind: friction
log:
- '2026-11-28 open created codescout:9d8e9cfc-218b-433f-bfe5-3d547c06d7c4'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened:** On 2026-11-28 in claude-plugins, `trackers apply` moved reconnaissance-patterns into the existing collection `codescout/recon` (mapping `target.existing = true`). `trackers check` then exited 1 with four blocking items: `docs/boxes/codescout/recon/scripts/check.py`, `lessons.py` and `scripts/tests/test_check.py`, `test_lessons.py` are "in the collection folder, and the plan writes no entry there".

**Evidence:** The four files are the verbs of a box template, committed before the move. `codescout box recon check` reports no findings and the verbs run, so the box is sound.

**What I did:** The user chose to commit the written entries and leave the scripts out; they were already committed.

**Wanted:** `check` skips `scripts/` of a collection, as a box does.

## Closed

Swept 2026-12-17. Fixed in d17625de5.
