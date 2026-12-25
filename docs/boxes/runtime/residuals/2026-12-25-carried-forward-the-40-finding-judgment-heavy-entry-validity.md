---
kind: entry
status: open
title: 'carried forward: the 40-finding judgment-heavy entry-validity population, deferred intact with its re-derivation'
created: 2026-12-25
direction: collections
entry_kind: residual
log:
- '2026-12-25 open created codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

**Origin:** `HY-28` of the hygiene box: the 40-finding judgment-heavy entry-validity population, deferred intact with its re-derivation


**Valid:** conditional — the next tracker-hygiene sweep triages this population

**Type:** hit (deferred by scope decision, not rejected)

**Sweep:** 2026-09-11

**Status:** open — carried forward at the operator's explicit request ("add a task for C-judge
to NOT forget"), so it is a named worklist item rather than a finding left to recompute.

**What was deferred.** The 2026-09-11 sweep was scoped to A (bug-file claim hygiene) + B
(catalog edge repair) + C-mech (mechanical tracker fixes). The judgment-heavy entry-validity
population was deferred intact. **Measured 2026-09-11 ~09:45 local, at HEAD `1a34a131`, branch
`experiments`, `scope="project"`:**

| check | count | why it needs a per-item verdict |
|---|---|---|
| `entry_cited_from_outside_but_undeclared` | 17 | Each needs a decision on whether the entry should declare a `**Valid:**` class, priced by cross-file citation count (`exposure ≥ 5`), not by age. |
| `cited_prefix_with_no_definer` | 9 | A prefix cited with no `## PREFIX-N` heading anywhere. `TC-N` alone is cited 120× across 15 files and declared by nothing — and `docs/issues/archive/2026-09-04-a-namespace-owned-outside-the-corpus-cannot-declare-itself.md` argues some of these are namespaces owned *outside* this corpus, which cannot declare themselves here. |
| `entry_conditional_past_due` | 5 | A `conditional — <event>` whose event has passed. Retire, repoint, or re-date — three different verdicts. |
| `prefix_conflicts_live` | 3 | From `link_scan`, not `doctor`. `T-N` is the known case (`docs/issues/archive/2026-09-02-prefix-t-collides-again-with-the-zero-padding-protection-gone.md`, open). |
| `entry_dated_stale` | 2 | `dated` past the freshness threshold; needs re-derivation of the underlying fact, which is the work. |
| `params_status_drift` | 2 | `doctor` calls it a HEURISTIC, silent on ~8.6% of real disagreements, and both error directions possible. Requires reading the body and deciding which side is right. |
| `terminal_status_without_fix_anchor` | 1 | `docs/issues/archive/2026-09-10-a-conflicted-merge-yields-a-patch-id-and-it-is-the-wrong-one.md` — needs the real fix SHA + patch-id, and `doctor` warns the two hashes already in its prose are the commits it was *observed* at, so a reader scanning for provenance finds one and stops. |
| `validity_unparseable` | 1 | `prompt-hamsa-audit-log:A-39` — `**Valid:** dated 2026-09-09; the window closes 2026-09-23.` Needs a verdict on which grammar branch was meant (`dated` takes no trailing text; only `conditional — <event>` carries one). |

**Re-derive, do not cite this table.** Every number above decays, and three of the checks are
priced on citation counts that move with every commit:

```
librarian(action="doctor")   # read summary.by_check, NOT the violations array
librarian(action="link_scan") # read counts.prefix_conflicts_live
```

**Two caveats this entry owes, both required of any finding recorded here.**

1. **These counts are project-scoped and the population is larger.** The same `doctor` run
   reported **116 further entry-validity rows scoped out to 7 other project roots**
   (`catalog_health.entry_validity_scoped_by_project`). Exposure is *not* scoped — a codescout
   entry cited from a sibling repo still counts toward its `exposure` — so the worklist is
   project-local while the risk is not. A sweep that reports "40" without this sentence is
   publishing a floor under the name of a total (`issue-clusters:IC-20`).
2. **A finding here is not automatically a fix.** Several of these checks' own `detail` strings
   end *"this is a worklist, not a verdict"*, and `cited_prefix_with_no_definer` has a filed
   argument that part of its population is correct-by-construction. Expect rejects; [[codescout-hygiene:HY-27]] is
   this sweep's evidence that the reject rate on doctor-sourced findings is high.

**Also deferred, for a different reason — do not fold these in.** `open_bug_cited_from_source`
× 2 (`2026-08-31-peer-commit-captures-another-sessions-working-tree.md`,
`2026-09-02-a-test-fixture-interpolates-a-path-into-json.md`). These are not judgment calls,
they are *reproduction* work: `CLAUDE.md` § *Bug Tracking* requires running the reproduction
before reading the fix plan, because the plan is a hypothesis about the reproduction. Triage
them from a bug-fix session, not a hygiene sweep.

**Update, same day — one of the two is closed, and the check was right about it.**
`2026-09-02-a-test-fixture-interpolates-a-path-into-json.md` was worked from its reproduction
and archived on 2026-09-11 (now `docs/issues/archive/…`, id `29ad7fe92aa61e79`, was
`29ad7fe92aa61e79`). The fix had landed **nine days earlier** — `52cb0930` and `0dd22d9f`, both
on `experiments` — with CI verification and a mutation-checked regression test already written
into the record; all that was missing was `status: fixed`, a `closed:` date and a structured
`## Fix provenance` carrying the patch-ids. That is precisely the state
`open_bug_cited_from_source` exists to name, and it is a **throughput** failure rather than a
knowledge one: nobody had to discover anything. `2026-08-31-peer-commit-captures-another-sessions-working-tree.md`
remains open and is a different shape entirely — a recurring-instance log with 7+ instances and
a `## Candidate remedies` section, so it has no single fix to verify and must not be triaged
the same way.

**Rests on:** `librarian(action="doctor")` at HEAD `1a34a131`; `bug-claim-liveness-session-log:W-1`;
`HY-27`.

**Promoted from:** [[2026-09-11-carried-forward-the-40-finding-judgment-heavy-entry-validity]]
