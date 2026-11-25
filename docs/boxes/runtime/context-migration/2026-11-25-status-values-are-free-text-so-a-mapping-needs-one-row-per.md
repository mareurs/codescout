---
kind: entry
status: open
title: Status values are free text, so a mapping needs one row per raw string
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
status_since: 2026-11-25
---

**What happened:** the 30 record-bearing trackers carry free-text statuses, for example `fixed-verified.`, `mitigated for e4a…`, `open · severity`, `open. /code-review`, `proposed · opened`, `done 2026-08-31`. `status_map` must list each raw string. The mapping for one tracker needs a class decision for each string, and the same word recurs with different suffixes.

**Evidence:** the inventories of `architecture-boundary-session-log`, `artifact-identity-session-log`, `embedder-stack-ops-session-log` and `open-issue-work-queue` report 4 to 10 distinct raw strings for 2 to 4 real statuses. My generator (`gen.py`, attached to the design lesson) classes them by their first word.

**Wanted:** `status_map` keys that match by first word or by prefix, with the full strings listed in the review.
