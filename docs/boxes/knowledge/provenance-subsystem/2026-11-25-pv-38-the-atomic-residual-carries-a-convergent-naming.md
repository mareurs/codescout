---
kind: entry
status: settled
title: 'PV-38: The atomic residual carries a convergent-naming signature, rarer in-repo than in English'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-38
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** The atomic residual carries a convergent-naming signature — rarer in-repo, commoner in English
**Detail:** Tests the challenge that atomic unsourced-ness is commonness rather than genuine novelty. Descriptors computed on 221 atomic-unsourced references against 414 atomic-SOURCED as control (never absolute). General-English proxy built from human-typed prose across the corpus (2,004 user-text documents, 15,323 distinct words, system-reminders stripped) — independent of any repo's identifier vocabulary. RESULT, both descriptors point the same way: in-repo DF ratio median 0.0055 unsourced vs 0.0071 sourced (unsourced are RARER in the repo), while prose rate median is 0.0035 vs 0.0010 (unsourced are ~3.5x MORE common in ordinary English) and 31.2% of unsourced vs 20.5% of sourced appear in >1% of prose documents — a 1.52x enrichment. Atomic-unsourced references are simultaneously peripheral to the codebase and central to English, which is the convergent-naming signature: an agent reaching for the obvious word. The enrichment is real but partial — 68.8% of the population does NOT carry it — so this lowers the floor without eliminating it. ROUND 7 CORRECTION: prose rate is the WEAKER of the two available discriminators and it was blind to the dominant mechanism. Cross-repo breadth separates the populations far more cleanly ([[provenance-subsystem-recovered-entries:PV-39]]), and the contamination the prose proxy suffers from — the user's own jargon scoring as ordinary English — is only 3.6% of the population, so the caveat was real but small. Its direction is also favourable: contamination inflates the convergent-naming count, so the genuine fraction is understated rather than overstated, and the finding survives its own limitation.
**Evidence:** round6.json
**Gated on:** -

#### PV-38 — The atomic residual carries a convergent-naming signature, rarer in-repo than in English
`finding` · **settled**
