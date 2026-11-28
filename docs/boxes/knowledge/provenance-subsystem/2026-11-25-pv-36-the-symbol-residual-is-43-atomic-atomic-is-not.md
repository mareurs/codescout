---
kind: entry
status: settled
title: 'PV-36: The symbol residual is 43% atomic — atomic is NOT irreducible, only unshrinkable-by-matching'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-36]]
**Type:** finding
**Status:** settled
**Priority:** med
**Title:** The symbol residual is 43% atomic — atomic is NOT irreducible, only unshrinkable-by-matching
**Detail:** Review proposed splitting qualified symbols on the language separator, as the symbol analogue of basename/stem/parent. FACTUAL CORRECTION: the tokeniser already does this — IDENT_RE matches maximal [A-Za-z0-9_] runs, so `::`, `.`, `->` and `#` are separators and `SessionStore::rotate` has always been two independently-checked references. The untested analogue is MORPHOLOGICAL (camelCase / snake_case components), which round 5 ran. Of 6,594 first-use references: 4,781 symbol-shaped, 689 still unsourced after composition-aware matching (14.4% of symbols). Of that residual — 42.7% ATOMIC (single component, nothing to decompose); 57.3% multi-component, of which 47.3% have ALL components present in context (27.1% of the residual) and 94.4% have ANY (54.1%). Strict morphological recovery therefore shrinks the residual any model-based tier would address from 10.4% to 7.6% of all references, with 4.5pp of that atomic and irreducible. Answers the review's fork: recovery is real but partial, and the atomic fraction is the first positive evidence of genuine unsourced-ness. CORRECTION (round 6): the claim that the atomic fraction is a floor was WRONG. Atomic identifiers cannot shrink by better MATCHING, but they can shrink by better CLASSIFICATION — the axis this programme has now been burned on three times ([[2026-11-25-pv-30-there-is-a-fourth-state-invented-and-the-unit:PV-30]], F-5, here). A single-morpheme PascalCase identifier receives the loose bound from the F-5 fix, so ordinary vocabulary that also resolves in the repo index (Workspace, Project, Agent) is admitted. Measured in [[2026-11-25-pv-38-the-atomic-residual-carries-a-convergent-naming:PV-38]]: atomic-unsourced references are simultaneously RARER in-repo and MORE COMMON in human prose than the atomic-sourced control, which is the convergent-naming signature. The floor is real but lower than 4.5pp and not yet bounded.
**Evidence:** round5.json; round6.json
**Gated on:** -
