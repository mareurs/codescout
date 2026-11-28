---
kind: entry
status: settled
title: 'PV-2: M1''s verdict rests on a biased sample'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-2
**Type:** finding
**Status:** settled
**Priority:** -
**Title:** RESOLVED — M1 survives in the large regime, and strengthens there
**Detail:** Round 2 ([[2026-11-25-pv-8-large-context-regime-reconstructed-from-langfuse:PV-8]]) reconstructed 64 sessions from Langfuse request payloads and compared LARGE vs SMALL within the same instrument. M1-line COLLAPSES with context size: <400KB median 24.1% -> >=1MB median 9.9% (2.4x lower); by band 13.1/38.1/31.9/29.0/6.6% across 50-150KB/150-400KB/400KB-1MB/1-2.5MB/2.5MB+. M1-ident moves the other way (10.1% -> 20.5%): huge contexts reuse a denser identifier vocabulary while leaving far more LINES untouched. The >60% kill condition is nowhere near in the regime the transcript probe could not see. Context economics is a BIGGER win exactly where it matters most. || CORRECTED 2026-08-04 (round 14, [[2026-11-25-pv-62-stratifying-by-size-selected-for-the-artifact-that:PV-62]]). 'The large regime' was not a context-size regime. The Langfuse bands are defined by total context size and base64 screenshots MAKE context large, so the top band was 11 of 13 browser sessions (81.2% of its tool bytes) and XL was 1 of 14 (19.9%). Dropping browser-bearing sessions entirely leaves the top band at n=2. Per-band line utilisation on clean sessions: S 19.0% (n=10), M 35.7% (n=13), L 32.8% (n=14), XL 31.5% (n=13), XXL 6.2% (n=2). There is no decay with context size across the bands that have real n — utilisation RISES from S to M and then plateaus. The decline was the top band, and the top band was browser. Pooled M1 moves 15.2% -> 29.1% on exclusion; the >60% kill condition still does not fire, so M1 survives, but the addressable waste shrinks by 59% (unused tokens 9.65M -> 3.94M) and 51% of all context measured in this study was browser payload.
**Evidence:** round2_langfuse.json; RESULTS.md 0.2; round14_names.json; round14_probe.json; round14.json; round14_bands.json; round14_transcripts.json
**Gated on:** -

### PV-2 — M1's verdict rests on a biased sample

The compaction check was the pre-registered invalidator and it came back
*conditionally* bad. Pooled compaction is 3.0% (90/2,997), which is benign. Split
by session length it is not:

| records | n | compacted |
|---|---:|---:|
| < 100 | 1964 | 0.0% |
| 100–500 | 866 | 1.9% |
| 500–1500 | 72 | 5.6% |
| 1500–5000 | 72 | 65.3% |
| ≥ 5000 | 23 | **100.0%** |

Every session in the top band is compacted — precisely the high-injected-context
sessions M1 most needs. All compacted sessions were excluded, so **M1 is measured
on the small-and-medium regime only** and is biased in an unknown direction with
respect to the large-session regime where context economics would matter most.

**The available fix ([[2026-11-25-pv-8-large-context-regime-reconstructed-from-langfuse:PV-8]]):** the local Langfuse instance holds 65,722
observations whose request payloads contain the **full `messages` array** — the
literal context at emission time, up to 4.7 MB per request. That is the only
route to the compacted regime. Coverage is 2026-06-19 → 2026-07-22 (~1 month),
not the full corpus.
