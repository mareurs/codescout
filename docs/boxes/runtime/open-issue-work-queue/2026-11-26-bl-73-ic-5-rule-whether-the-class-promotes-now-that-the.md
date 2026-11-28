---
kind: entry
status: done
title: 'BL-73: IC-5: rule whether the class promotes, now that the blocker it named is gone'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-73
**Next:** Nothing owed — the ruling is in [[ic-5-repro-env-diverges-from-gate-env:IC-5]]'s `**Promotes to:**` field and is overturnable by showing any cited file, tag or commit wrong.
**Phase:** 1
**Status:** done
**Status note:** **done** 2026-09-12 — ruled: the class had ALREADY promoted as a rule, per-member, into `CLAUDE.md` § *Development Commands*; the `H` destination on file was drift and is repointed. Class-level sentence deliberately NOT written
**Task:** [[ic-5-repro-env-diverges-from-gate-env:IC-5]]: rule whether the class promotes to `H` — its in-lane mechanism shipped 2026-09-02 (`58d85263`, `c06ecc28`) and two sibling axes grew their own guards, so the half-mechanism premise the ruling rested on is dead

### BL-73 — IC-5: rule whether the class promotes, now that the blocker it named is gone

`IC-5` (`docs/trackers/issue-clusters/IC-5-repro-env-diverges-from-gate-env.md`) is deliberately
held un-promoted, and its `**Promotes to:**` field states the reason is a **ruling**, not a count:
whether a mechanism covering the local-vs-lane half **and not the in-lane half** clears this
ledger's bar for a rule.

**That premise was falsified on 2026-09-12** and the entry now records it. The in-lane half shipped
on 2026-09-02 in two commits naming the entry in their own subjects — `58d85263` pinned the wine
lane to the local loop's version via the WineHQ apt repo, `c06ecc28` dropped nine of the fifteen
group-6 skips and re-measured. The sentence calling that work owed was written at 20:56 the same
day, **16.5 hours after both passes landed**, so it was wrong at authoring time rather than decayed.

Two further findings bear on the ruling. Two of the class's other axes have since grown guards of
their own, each with an explicit anti-vacuity test — `tests/feature_lanes.rs` for the feature-flag
members and `tests/embedder_env_isolation.rs` for the ambient-env ones. And the membership is
materially larger than the text claims; derive it with `python3 scripts/probe-cluster-census.py`
rather than reading a stored figure.

**RULED 2026-09-12 — done.** The question could not be answered as posed: both premises were false.
The in-lane half had shipped, and the class was not waiting to promote — **it had already promoted
twice, into `CLAUDE.md` § *Development Commands*, unrecorded.** The lean-lane vacuity bullet and the
`server-stack` bullet each state this class's claim for one axis; the latter is not an inference,
since that member's own Fix section says it was fixed *by adding a bullet to `CLAUDE.md`*.

The `H` pointer was **drift** — `docs/trackers/codescout-usage-hookify.md` holds `H-N`
entries citing `IC-6` and `IC-18` and none from this class, so the promotion adjudicated 2026-08-31
never landed where it said. Repointed to `CLAUDE.md` § *Development Commands*.

**The class-level sentence is deliberately not written**, and that is the substantive half. Each
axis needs a differently-worded warning at the surface it is read from — the entry's own text
observes that one vacuity is announced by a flag that IS present and the other by one that is
ABSENT, and that a reader who has internalised the first still misses the second. A single general
sentence covering both is the *"rule without a mechanism produces advice"* shape this ledger
refuses.

Full reasoning, with every citation, is in `IC-5`'s `**Promotes to:**` field. Overturnable by
showing any cited file, tag or commit wrong.

**What this does not settle:** `IC-5` still re-fires `entry_conditional_past_due` — that check is a
standing worklist with no discharge state, by design, so a re-declaration never silences it.
