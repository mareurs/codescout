---
kind: entry
status: blocked
title: Status values are free text, so a mapping needs one row per raw string
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
- '2026-12-17 open -> blocked codescout:post-release-d16'
- '2026-12-18 edited:revisit_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:revisit_when codescout:53442150-b8fe-42da-8e11-5db8672645c2'
revisit_when: the operator decides whether status_map matches by first word or prefix
status_since: 2026-12-17
---

**What happened:** the 30 record-bearing trackers carry free-text statuses, for example `fixed-verified.`, `mitigated for e4a…`, `open · severity`, `open. /code-review`, `proposed · opened`, `done 2026-08-31`. `status_map` must list each raw string. The mapping for one tracker needs a class decision for each string, and the same word recurs with different suffixes.

**Evidence:** the inventories of `architecture-boundary-session-log`, `artifact-identity-session-log`, `embedder-stack-ops-session-log` and `open-issue-work-queue` report 4 to 10 distinct raw strings for 2 to 4 real statuses. My generator (`gen.py`, attached to the design lesson) classes them by their first word.

**Wanted:** `status_map` keys that match by first word or by prefix, with the full strings listed in the review.

## Now

Waits on the operator: whether `status_map` should match by first word or prefix. `status_of` in `plan.rs` looks up the whole normalised string, and `normalise_status` in `index_rows.rs` cuts only at a few separators; `references/mapping.md` still says every word. Checked 2026-12-17.
