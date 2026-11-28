---
kind: entry
status: settled
title: 'PV-7: The one robust result is about retrieval shape, not provenance'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-7
**Type:** finding
**Status:** settled
**Priority:** med
**Title:** REFUTED AS STATED — 'structured retrieval is ~3x more efficient' was a composition artifact
**Detail:** The programme's supposedly most robust result does not survive [[provenance-subsystem-recovered-entries:PV-57]]. The pooled comparison (symbol_lookup 72.3% vs file_read 35.0%) compared unlike populations: file_read's pool is **81.6% non-source or non-repo content** (lockfiles, generated code, fixtures, logs, external files). Like-for-like, file_read of actual repo SOURCE runs at **77.0%** — at or above symbol_lookup's 72.3% and search's 71.6%. codescout's file reads are not inefficient; its file_read METRIC was diluted. The correct statement is that retrieval of repo source is uniformly well-utilised (72-77%) regardless of tool, and everything else is not.
**Evidence:** round13.json; [[provenance-subsystem-recovered-entries:PV-57]]
**Gated on:** -

### PV-7 — The one robust result is about retrieval shape, not provenance

Per-source-type utilisation, pooled over 4.36 M injected tokens:

| source type | share of context | line util. | identifier util. |
|---|---:|---:|---:|
| file read | 29.0% | 57.2% | 31.6% |
| tool output (shell) | 19.6% | **26.3%** | 14.7% |
| symbol lookup | 15.2% | **74.4%** | 22.8% |
| search (grep/glob) | 8.1% | **73.3%** | 22.4% |
| skill / skill listing | 7.9% | **5.0%** | 10.0% |
| user prompt | 7.0% | 14.7% | **70.8%** |
| tracker / memory | 5.3% | 60.6% | 19.8% |
| hook-injected context | 3.4% | 51.1% | 9.3% |
| subagent return | 2.1% | 44.9% | 15.8% |
| edit acknowledgements | 0.8% | 2.3% | 4.5% |

**Structured retrieval is ~3× more context-efficient than raw retrieval.**
Skills + shell output + edit acks are ~28% of context at ≤26% line utilisation.
This is actionable today, needs no attribution machinery, and is arguably the
probe's highest-value output. It should not be allowed to disappear because it is
not the thing the programme set out to find.

---
