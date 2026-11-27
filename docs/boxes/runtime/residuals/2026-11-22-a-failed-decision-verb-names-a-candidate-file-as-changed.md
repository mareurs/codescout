---
kind: entry
status: done
title: A failed decision verb names a candidate file as changed when its pre-image or blob cannot be read, even if the door failed before it wrote that file
closed: 2026-11-27
created: 2026-11-22
direction: box
entry_kind: finding
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: Implementer concern on c40506a40 (fix round 2), now cecf7431d
status_since: 2026-11-27
---

`changed_after_failure` (src/cli/boxes/write.rs) counts a candidate as changed when its pre-image (`Reach.pre`) is an error or its blob cannot be read now, so that `land_decision` words it and the commit line names it. The cost: a candidate the door never reached (for example the second old decision of a supersede whose pre-image read failed) is also named, as written and not recorded, although the call did not write it. The author judged this harmless but noisy. Fix direction: read the blob again after the failure and name the file as unreadable in the refusal, in its own words, instead of a not-recorded note that says it was written.

## Closed

Fixed 2026-11-27: changed_after_failure returns a Touched struct; an unreadable candidate gets its own note and stays off the commit line. land_decision takes one &Touched. Two tests fail under the pre-fix mutation; gate green.
