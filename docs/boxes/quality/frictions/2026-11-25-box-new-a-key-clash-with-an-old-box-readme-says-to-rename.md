---
kind: entry
status: inbox
title: 'box new: a key clash with an old box readme says to rename the folder, and renaming does not remove the clash'
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-25
tool: codescout box new
---

codescout box new residuals runtime/residuals refused: 'the new collection ... has the key runtime-residuals, which docs/boxes/runtime-residuals/readme.md already has; give the collection another folder name'. The old box runtime-residuals holds a readme with that key, so the remedy that fits is to move the collection and remove that box readme, not another folder name. The text could name the holder and offer both.
