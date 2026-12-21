---
kind: entry
status: in-force
title: Calibrate against a known-good instrument on the overlap before extending one
anchors:
- docs/boxes/runtime/probes/readme.md sha256:376ad91d6a0a43ee879b145f3a633fe318b56a67560896620305fbf81f1caf1b
created: 2026-11-26
entry_kind: law
log:
- '2026-11-26 in-force created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-11-26 in-force confirmed codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-02-25
status_since: 2026-12-21
---

**Calibrate against a known-good instrument on the overlap before extending one.**
`friction-probe.py` was checked against [[2026-08-15-tool-usage-investigation:TU-7]]'s published immediate-repeat figures first
— ratios 0.9 / 0.82 / 0.63 with the ordering preserved — and only then trusted for the
families [[2026-08-15-tool-usage-investigation:TU-7]] never measured. A ratio near 1 licenses the extension; a large one
localises a defect in the *new* instrument.

## Reaffirmed

2026-11-26: The file it is anchored at changed in the move of the probes to boxes; the rule itself is unchanged.

2026-12-21: Checked docs/boxes/runtime/probes/readme.md diff (7df9d387c, 87bd69305 only removed template-duplicate sections and aligned summaries); this measurement law is unchanged.
