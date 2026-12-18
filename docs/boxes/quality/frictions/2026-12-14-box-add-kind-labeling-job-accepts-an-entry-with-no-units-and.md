---
kind: entry
status: wontfix
title: box add --kind labeling-job accepts an entry with no units and says nothing, though the sheet then has no timeline and its rows of no session id have no known repo
closed: 2026-12-18
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:05736706-fdc7-4529-8c90-06ab38a3a37e'
- '2026-12-14 edited:title codescout:05736706-fdc7-4529-8c90-06ab38a3a37e'
- '2026-12-18 inbox -> wontfix codescout:53442150-b8fe-42da-8e11-5db8672645c2'
session: 05736706-fdc7-4529-8c90-06ab38a3a37e
severity: low
status_since: 2026-12-18
tool: box
---

## Now

No warning at filing time. Seen 2026-12-14: the owner of an s1-8 sheet filed it with no `units`, saw `hasUnits:false` in the API and read it as "no segment view". The readme did not say more, and the terminal then refused every row ("the repo of this item is unknown").

State after the external consumer commit e66a06d: the terminal no longer refuses a row of unknown repo, so this is low. A sheet with no `units` still has no timeline, and a row whose first cell is not a session id (for example `dev#11`) has no known repo for the private check.

Wanted: `codescout box ... add --kind labeling-job` with no `units` prints one line saying what the page then lacks.

## Closed

Triage 2026-12-18: the labeling-job kind exists in no readme or code of this repository; it belongs to the consumer repository, where a collection script could print the line.
