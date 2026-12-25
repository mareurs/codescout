---
kind: entry
status: done
title: D9 fires hardest on the most actively maintained trackers, because `list_stale` measures bookkeeping, not staleness
closed: 2026-12-25
created: 2026-08-16
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-3 — D9 fires hardest on the most actively maintained trackers, because `list_stale` measures bookkeeping, not staleness

**Kind:** false-positive-pattern · **Sweep:** 2026-08-16 · **Status:** open

`artifact_refresh(list_stale, threshold_hours=168)` returned 17 artifacts. **15 of them
report `refresh_count: 0, last_refreshed_at: null`** — they have never recorded a refresh
cycle at all. That set includes `structural-debt-refactor.md`, `capability-proposals.md`,
`open-issue-work-queue.md` and `tool-usage-patterns.md`, all of which were hand-edited
within days of the sweep, one of them the same day.

The query does not measure "this body is stale". It measures "no refresh cycle was ever
recorded", and recording one requires passing `commit_refresh=true` on the update.
Hand-maintained trackers — which is most of them — never do. So the detector's ranking is
inverted: the more a tracker is edited by hand, the more reliably it appears stale.

**Consequence for the sweep:** D9 findings cannot be read as a work list. All 17 were
deferred per the skill's defer-by-default rule, which turned out to be exactly right for
the wrong-looking reason.

**Proposal (needs a second sweep to confirm):** D9 should either filter to artifacts whose
augmentation prompt is mechanical (gather-driven), or cross-check `last_refreshed_at`
against the file's git mtime and drop any artifact touched more recently than the threshold.
A tracker edited today is not stale whatever its refresh counter says.

## Closed

the detector D9 and list_stale are gone; a test keeps them out

Evidence: ../claude-plugins/codescout-companion/skills/tracker-hygiene/tracker-hygiene.test.sh
