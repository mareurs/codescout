---
kind: entry
status: open
title: '`read_file` on librarian-managed trackers (`docs/trackers/*.md`): 97 refusals in 14 days, should be `doc(action=get)`'
created: 2026-11-08
entry_kind: friction
status_since: 2026-11-08
---

### U-57 — `read_file` on librarian-managed trackers (`docs/trackers/*.md`): 97 refusals in 14 days, should be `doc(action=get)`

**Valid:** dated 2026-11-08

**When:** Pika audit, window 2026-10-25..2026-11-08, `err_family='librarian_managed_artifact'`.

**Pattern (Iron Law 4 / librarian guide "Backing Store, Not a Docs Folder"):** reading a tracker file by raw path.

**Tool called:** `read_file`, e.g. `{"path":"docs/trackers/issue-clusters.md"}` and `{"path":"docs/trackers/open-issue-work-queue.md"}`.

**Should have called:** `doc(action="find", semantic=...)` then `doc(action="get", id=..., heading=...)`.

**Whistle delivered:** yes, a refusal pointing at `doc`.

**Recurrence:** 97 in the window (35 in the last 7 days per `pika_observations` id 13), 178 lifetime.

**Severity:** low (one wasted call per slip; no data loss since the guard blocks the read).

**Status:** open. Candidate cause: tracker paths are listed in prose docs the model reads before it learns the catalog route; not verified.
