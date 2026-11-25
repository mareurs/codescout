---
kind: entry
status: open
title: A failed decision verb names a candidate file as changed when its pre-image or blob cannot be read, even if the door failed before it wrote that file
created: 2026-11-22
direction: box
entry_kind: finding
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: Implementer concern on c40506a40 (fix round 2), now cecf7431d
status_since: 2026-11-22
---

`changed_after_failure` (src/cli/boxes/write.rs) counts a candidate as changed when its pre-image (`Reach.pre`) is an error or its blob cannot be read now, so that `land_decision` words it and the commit line names it. The cost: a candidate the door never reached (for example the second old decision of a supersede whose pre-image read failed) is also named, as written and not recorded, although the call did not write it. The author judged this harmless but noisy. Fix direction: read the blob again after the failure and name the file as unreadable in the refusal, in its own words, instead of a not-recorded note that says it was written.
