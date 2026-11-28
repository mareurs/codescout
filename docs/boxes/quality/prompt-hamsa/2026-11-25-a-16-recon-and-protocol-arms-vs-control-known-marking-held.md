---
kind: entry
status: partial
title: 'A-16: recon and protocol arms vs control: KNOWN-marking held only where Phase 0 actually ran, "fewer calls" FAILED,'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 partial created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-16
**Date:** 2026-07-10
**Artifact:** 3-arm × 3-direction subagent bug-hunt A/B: bare control vs +reconnaissance-skill vs +exploration-protocol v1 (prompt-prepend proxy for hook injection)
**Gap:** Which injected exploration guidance improves subagent bug-hunting on a codescout+trackers project — and does the protocol's Phase-0 (memories + bug ledger + guide) change behavior at all
**Move:** 9 sonnet agents, identical per-direction briefs (D1 format-aware reads, D2 path display, D3 error contract), arms differ only in prepended block; every finding verified by main agent against bytes + ledger; adherence bound from transcripts
**Prediction:** Registered pre-dispatch: C marks rediscoveries KNOWN while A/B re-report them as new; C precision ≥ others; C total calls lower despite bootstrap
**Confidence:** medium at n=3/arm — provisional in both directions
**Outcome:** MIXED. KNOWN-marking held only where Phase 0 actually ran: C2 marked the filed pin-gap bug KNOWN by catalog id; C1 skipped the memory+ledger steps (adherence 2/3) and re-reported the filed cap bug as new, as did control A1 and (woven into a novel finding) B2. Precision: control produced the only clear false positive (A2 glob-absolute-leak — refuted by post_process root-stripping it never traced); B and C had zero FPs. 'C uses fewer calls' FAILED (C 126 vs A 114, B 109). Arm signatures real: recon → doc-vs-code findings + live-run verification (B3 path_security doc-drift; B1 live-verified toml_key failures); protocol → ledger-aware + guide-anchored contract findings (C3 graded sites against get_guide(error-handling)); control fully competitive on raw discovery (A3 found the batch's top bug: librarian RecoverableError downcast mismatch). Yield: 4 new HIGH bugs + omnibus filed 2026-07-10. Control contamination noted: A3 spontaneously called memory+get_guide (CLAUDE.md reaches subagents). Also resolves [[2026-11-25-a-15-same-repo-subagents-never-learn-project-memories-exist:A-15]]'s n=1 smoke: HELD (memory@call1, architecture read@call3, 1 grep/21 calls, symbols-first).

## A-16 — recon and protocol arms vs control: KNOWN-marking held only where Phase 0 actually ran, "fewer calls" FAILED, and the control found the batch's top bug

**MIXED.** C2 marked a filed bug KNOWN by catalog id; C1 skipped the memory+ledger steps and
re-reported a filed bug as new, as did control A1 and B2. Precision favoured the treatments — the
control produced the only clear false positive, B and C had none. *"C uses fewer calls"* failed
outright (C 126 vs A 114, B 109). Arm signatures were real (recon → doc-vs-code findings and
live-run verification; protocol → ledger-aware, guide-anchored contract findings) but the control
stayed fully competitive on raw discovery, finding the batch's top bug. Also resolves [[2026-11-25-a-15-same-repo-subagents-never-learn-project-memories-exist:A-15]]'s n=1
smoke: HELD. Control contamination noted — A3 spontaneously called memory + get_guide, because
CLAUDE.md reaches subagents.
