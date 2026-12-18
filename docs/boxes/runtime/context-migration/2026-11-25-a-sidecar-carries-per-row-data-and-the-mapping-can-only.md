---
kind: entry
status: blocked
title: A sidecar carries per-row data, and the mapping can only retire it or keep it
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
- '2026-12-17 open -> blocked codescout:post-release-d16'
- '2026-12-18 edited:revisit_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:revisit_when codescout:53442150-b8fe-42da-8e11-5db8672645c2'
revisit_when: the operator decides whether trackers gets sidecar carry before the migration era ends
status_since: 2026-12-17
---

**What happened:** 11 flat trackers have a sidecar (`docs/augmentations/docs-trackers-<name>.yaml`): `capability-proposals`, `claim-decay`, `codescout-usage-frictions`, `codescout-usage-hookify`, `open-issue-work-queue`, `provenance-subsystem`, `reconnaissance-patterns`, `review-catches`, `system-retrospective-improvements`, `tool-usage-patterns`, `tracker-hygiene-log`. The sidecar of `review-catches` holds per-row fields (`promotion`, `lesson_home`, `promoted_to`) and a prompt that describes how to use them. `sidecar = "retire"` deletes the file. `{ keep = "<reason>" }` keeps a file that now points at a path that no longer exists.

**Cost:** I parked all 11 trackers, because no mapping key carries the fields into the entries.

**Wanted:** `sidecar = { carry = { <column> = <entry field> } }`, or a rule that the fields of a sidecar become fields of the entry.

## Now

Waits on the operator: whether to add `sidecar = { carry = { column = entry field } }` to `trackers` before the migration era ends. `SidecarSpec` has only `retire` and `keep` (`src/librarian/tracker_migration/mapping.rs:213`), so the 11 trackers with a sidecar stay parked. Checked 2026-12-17.
