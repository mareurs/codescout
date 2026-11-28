---
kind: entry
status: open
title: 'PV-5: M3 passes its threshold but does not measure confabulation'
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-5
**Type:** finding
**Status:** open
**Priority:** high
**Title:** M3 passes its threshold but does not measure confabulation — premise void
**Detail:** Structural: a token only counts as a reference if it RESOLVES in the repo symbol index, so invented symbols never enter the numerator. M3 measures references to real repo entities absent from context — a recall metric, not a hallucination metric. Round 4 sharpens the recall reading: with composition-aware matching the corpus-wide median falls from 18.7% to 6.2% (IDF-weighted 6.5%), and the residual is almost entirely SYMBOL-shaped — path-unsourced median is 0.0%, symbol-unsourced 8.6%. So the metric now cleanly measures one thing: symbol references the agent produced without a matching source in context. That is a coherent quantity; it is simply not confabulation.
**Evidence:** round4.json; RESULTS.md 3
**Gated on:** [[provenance-subsystem-recovered-entries:PV-12]]

### PV-5 — M3 passes its threshold but does not measure confabulation

**Structural, not a sampling problem.** The classifier only counts a token as a
codebase-specific reference if it **resolves** in the repo symbol index. An
invented symbol resolves nowhere, so it is filtered out before it can enter the
numerator. What M3 actually measures is *references to real repo entities that
were not in context* — a recall/instrumentation metric, not a hallucination
metric.

The inverse measure (symbol-shaped tokens resolving nowhere) was built and is
**unusable as-is**: 2,755 candidates against 2,086 resolved references (132%),
dominated by tool-parameter names (`start_line`, `old_string`, `file_path`), git
SHAs, unicode escape fragments, other repos' paths and third-party API names —
not by invented symbols.

**Consequence for the kill condition:** *"M3 > 40% → confabulation detection is
noise"* was neither confirmed nor refuted. **It was not tested.** Measuring
confabulation needs a different instrument and a ground-truth labelling pass
([[provenance-subsystem-recovered-entries:PV-12]]).
