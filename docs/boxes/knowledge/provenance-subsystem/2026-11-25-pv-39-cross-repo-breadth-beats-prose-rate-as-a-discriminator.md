---
kind: entry
status: settled
title: 'PV-39: Cross-repo breadth beats prose rate as a discriminator, and reveals the dominant mechanism'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-39]]
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** Cross-repo breadth beats prose rate as a discriminator, and reveals the dominant mechanism
**Detail:** Breadth needs no external wordlist — it comes from the eight per-repo symbol indexes that already exist — and it separates the populations twice as cleanly as the prose proxy. Median repos-where-the-token-appears: atomic-UNSOURCED 6.0 of 8, atomic-SOURCED control 3.0. Unsourced concentrates at breadth 6-8 (52% of the population); sourced concentrates at breadth 1-2 (44%). Cross-tab on the 221 atomic-unsourced (prose>1% of docs, breadth>=3 repos): ordinary vocabulary (hi/hi) 27.6%; CONTAMINATION CLASS (hi prose / lo breadth) only 3.6%; code-convention term (lo prose / hi breadth) **51.1%**; strongest genuine candidates (lo/lo) 17.6%. The largest cell is the one the prose proxy could not see: terms common across codebases but absent from human prose (impl, mux, and kin). Combined, 78.7% of the residual is high-breadth and therefore convergent by one mechanism or another. Control check confirms the direction — atomic-SOURCED sits at 42.5% in the lo/lo cell versus 17.6% for unsourced, i.e. repo-specific tokens get sourced precisely because they are in context.
**Evidence:** round7.json
**Gated on:** -
