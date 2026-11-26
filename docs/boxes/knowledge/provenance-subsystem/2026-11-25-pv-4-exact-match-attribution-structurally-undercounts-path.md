---
kind: entry
status: settled
title: 'PV-4: Exact-match attribution structurally undercounts path references'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-4
**Type:** finding
**Status:** settled
**Priority:** -
**Title:** DONE — composition-aware matching implemented; recovers 28.1% of unsourced flags
**Detail:** Implemented per the audit: index every path's SEGMENTS and stems on the source side (a listing showing `c.rs` under `a/b` now resolves `a/b/c.rs`), and probe basename / stem / parent on the output side. Over 1,093 patches this cut unsourced references from 1,090 to 784 — a 28.1% recovery — confirming the audit's finding that path references are composed from context rather than copied. The audit's residual 45.6% implies a further ~34% class of full-string tokenisation misses that segment indexing only partially reaches; closing those needs a raw rescan, not a smarter tokeniser. Tier 2 prerequisite: satisfied.
**Evidence:** round3_gate.json; RESULTS.md 2
**Gated on:** -

### PV-4 — Exact-match attribution structurally undercounts path references

Audit of 577 nominally-unsourced references:

| trace in prior context | share |
|---|---:|
| full string present (matcher missed it) | 33.6% |
| basename present | 11.6% |
| stem present | 7.1% |
| parent directory present | 2.1% |
| **no trace at all** | **45.6%** |

Split by token shape the result is stark: **path-like references have no trace
only 2.2% of the time; symbol-like references 83.4%.** Paths are *composed* from
directory listings and partial paths rather than copied verbatim.

**Design constraint on Tier 2:** lexical matching must be composition-aware for
path-shaped references (basename / stem / parent-directory resolution), or path
provenance will be systematically misreported as unsourced. Symbol-shaped
references are where genuine unsourced-ness actually concentrates.
