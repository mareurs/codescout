---
kind: entry
status: in-force
title: Name what the predicate literally counts, then compare that to your question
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

**Name what the predicate literally counts, then compare that to your question.**
`cc.py` summed `message.usage` per JSONL line for months, inflating every cost figure
**2.1–2.6×**, because one completion is written as 2–3 lines each carrying an identical
usage dict (fixed 2026-08-20, `llm-proxy:38d80eb`). It returned a plausible number and
no error, which is why nothing raised.

## Reaffirmed

2026-11-26: The file it is anchored at changed in the move of the probes to boxes; the rule itself is unchanged.

2026-12-21: Checked docs/boxes/runtime/probes/readme.md diff (7df9d387c, 87bd69305 only removed template-duplicate sections and aligned summaries); this measurement law is unchanged.
