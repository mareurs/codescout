---
kind: entry
status: fixed-verified
title: 'box new: a key clash with an old box readme says to rename the folder, and renaming does not remove the clash'
closed: 2026-11-28
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-28
tool: codescout box new
---

codescout box new residuals runtime/residuals refused: 'the new collection ... has the key runtime-residuals, which docs/boxes/runtime-residuals/readme.md already has; give the collection another folder name'. The old box runtime-residuals holds a readme with that key, so the remedy that fits is to move the collection and remove that box readme, not another folder name. The text could name the holder and offer both.

## Closed

Fixed in 845b6d3e1 (patch-id 8bab5da71ec7) on experiments, reviewed by an Opus reviewer and green in the gate: Both frictions were real and are fixed. (1) In entry_args, kind=="collection" is now checked before the rel_path check. The refusal reads: kind "collection" makes a collection and takes no `collection` key; drop `collection` and pass rel_path="docs/boxes/<box>/<collection>/readme.md". The plain rel_
