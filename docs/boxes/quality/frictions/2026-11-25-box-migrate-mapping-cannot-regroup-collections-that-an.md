---
kind: entry
status: inbox
title: box migrate --mapping cannot regroup collections that an earlier migrate already moved to docs/boxes
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-25
tool: codescout box migrate
---

Tried on a clone of claude-plugins after the default migrate. Mapping {"boxes": {"runtime": ["runtime","residuals","recon"]}} gives 'problem: the mapping puts recon in runtime, and no collection recon exists in docs/trackers or in docs/boxes/runtime' (same for residuals), because recon lives in docs/boxes/recon/recon. The workaround that works: git mv the collection folder into the box and git rm the old box readme; box, box check and the bare name 'codescout box recon' then resolve. A mapping could read collections from docs/boxes too, or the problem text could name this git mv route.
