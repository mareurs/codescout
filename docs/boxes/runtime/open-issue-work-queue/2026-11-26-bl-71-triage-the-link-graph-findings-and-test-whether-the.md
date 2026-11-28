---
kind: entry
status: done
title: 'BL-71: triage the link-graph findings, and test whether the volume gate discriminates'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-71
**Next:** BOTH HALVES CLOSED 2026-09-01. (1) cited_prefix_with_no_definer (14): triaged, 8 are not citations, and the top FOUR by volume are all noise — the documented volume gate is anti-correlated with its purpose. Filed as docs/issues/2026-09-01-citation-volume-gate-selects-for-the-prose-it-excludes.md, tagged [[ic-2-gate-keyed-on-unobservable-event:IC-2]] (a proxy for an unobservable event, failing silently) after a peer argued the better fit. NOT fixed: re-checking the file's own options found two of four CIRCULAR — link_scan's prefix_is_known is false exactly when a prefix is neither declared nor defined, which is this check's entire population, so reusing it would zero the check rather than filter it. Remedy needs design. (2) entry_cited_from_outside_but_undeclared: 13 → 0, declared at user's direction after I initially declined. 4 invariant (R-45/50/51/104), 7 dated, 2 conditional; every date taken from the record (entry text, ## History, or the introducing commit) and every class justified at the declaration. [[2026-11-26-bl-58-listagents-omits-live-cross-profile-sessions-and-the:BL-58]] was not a judgement — it already declared `dated 2026-08-31` mid-line, invisible to column-0 detection, and was relocated. validity_unparseable stayed 0. Total findings did not drop: +1 dated_stale, +2 conditional_past_due, both worklists — undeclared-and-invisible became declared-and-visibly-due.
**Phase:** 1
**Status:** done
**Task:** Triage the link-graph findings — and check whether the volume gate is the wrong discriminator
**Bug:** [[2026-09-01-citation-volume-gate-selects-for-the-prose-it-excludes]]

### BL-71 — triage the link-graph findings, and test whether the volume gate discriminates

26 findings, but the likely shape is a **check defect, not 26 citation repairs**.

`cited_prefix_with_no_definer` (14) is dominated by prose acronyms: `SHA-N` is `SHA-256`
(19 citations), `UTF-N` is `UTF-8` (20), plus `RFC-N`, `GPT-N`, and `N-N` — the literal
`PREFIX-N` people write when *describing* the convention.

`get_guide("tracker-conventions")` says the check *"fires only above a citation-volume
threshold to stay quiet on incidental prose"*. But common acronyms are the **highest**-volume
tokens in a technical corpus, so volume is anti-correlated with the property it was chosen
to select for. `link_scan`'s resolver already suppresses these correctly
(`src/librarian/tools/link_scan/resolve.rs`, `prefix_is_known`); `doctor`'s check is its
deliberate complement and inherits no such gate.

Steps: triage the 14 into real vs acronym; check whether `TC-N` (106 citations) is genuine;
then decide between reusing the resolver's suppression and adding a shape rule. Handle
`entry_cited_from_outside_but_undeclared` (12) separately — that one is a real worklist and
should not be swept up in a check fix.


**done** 2026-09-01, both halves.

The 14 `cited_prefix_with_no_definer` were 8 non-citations, and the top four by volume were all noise — filed as `9b67295c125cfcb6`, tagged `IC-2`, and **now FIXED** at `d44a4409` (patch-id `f37ae73ffe72846ca0cceae19b9649f8c24b6a08`) by gating on **DISPERSION rather than volume**: 13 findings → 7, six noise prefixes suppressed, zero real ones lost. **Two of that bug's own four proposed options were circular** — `prefix_is_known` is false for exactly this check's population, so reusing it would have zeroed the check — and the shipped remedy was a fifth option neither of them named. That is the answer to the question this entry set out to ask: the volume gate does **not** discriminate, and dispersion does.

The 13 `entry_cited_from_outside_but_undeclared` went to **0** at `40c53197`: 4 invariant, 7 dated, 2 conditional, every date read from the record rather than stamped. `BL-58` needed only a mid-line declaration relocated.

*(Moved out of the queue table 2026-09-13. The section above is the PLAN — "steps: triage the 14 … then decide between reusing the resolver's suppression and adding a shape rule" — and this is the outcome, including the fix SHA and patch-id, which existed nowhere but that table cell.)*
