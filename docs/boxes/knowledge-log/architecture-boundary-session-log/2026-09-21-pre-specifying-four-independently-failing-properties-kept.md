---
kind: entry
status: done
title: Pre-specifying four independently-failing properties kept two holds from masking the failure
closed: 2026-09-21
created: 2026-09-21
entry_kind: win
status_since: 2026-09-21
archived: 2026-11-30
---

## W-4 — Pre-specifying four independently-failing properties kept two holds from masking the failure

**Valid:** dated 2026-09-21

**Observed:** The citation probe was briefed as four properties that can each fail alone — allocation, prose-entry creation, resolution, edge grain — plus four named controls, rather than as one question. The verdicts split inside a single property:

| property | verdict |
|---|---|
| P1 dual-home allocation | HOLDS |
| P2 prose adjudication entry | HOLDS |
| P3-A write-time `cites` **from** a prose ledger | **FAILS — refused by name** |
| P3-A'' write-time `cites` between two params rows | HOLDS |

**Counterfactual, with the evidence rather than the assertion.** A brief asking *"verify the citation path works"* would have reported that it works — because a citation path genuinely does (`P3-A''`), and P1 and P2 hold. The path that is unavailable is the one the design needs, and that asymmetry is exactly what a single verdict elides. The ADR would then have shipped resting on a write-time join that `append_entry.rs:194-201` refuses by name, with the refusal's own hint naming the alternative.

**The control that earned its place.** C3 asked whether an edge to `DRV-1` reaches `DRV-1` and not `DRV-2`. Without it, a mechanism resolving to *"some entry in that artifact"* passes both P3 and P4 while being useless for adjudication, since the whole point is to name which derived row a judgment is about. It held on the write path — and the same probe found the scanner path reports only `src_id`/`dst_id` with no entry at all, so the two paths differ precisely where C3 looks. A probe without it would have graded them the same.

**What this did NOT establish**, recorded because this ledger's own closing note asks for it: no scanner-derived edge was ever materialized. `link_scan` ran report-only by design, because `write=true` prunes project-wide and this is a shared checkout — so the surviving mechanism's *write* half is inferred from its report, not observed. And C4 bought the **precondition** for surviving a catalog loss, never the property; that needs an isolated catalog, which the probe deliberately did not create.

**Status:** validated.
