---
kind: entry
status: done
title: The census I built to validate the ADR cannot see the population the ADR is about
closed: 2026-12-17
created: 2026-09-21
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-6 — The census I built to validate the ADR cannot see the population the ADR is about

**Valid:** dated 2026-09-21

**Observed:** To upgrade ADR `docs/adrs/2026-09-21-tracker-state-splits-by-recoverability-not-by-shape.md (deleted; git log --all -- docs/adrs/2026-09-21-tracker-state-splits-by-recoverability-not-by-shape.md finds it)`'s three remembered incidents into a population, I designed a census on a retroactive fingerprint: `entry_high_water_<PREFIX>` in frontmatter never decreases, so `high_water − live_count` should name entries that were allocated and are gone.

The mark has **one production writer.** `references(upsert_int_line)` returns 8 sites: the definition, **6 test calls**, and one production caller — `augmentation.rs:1507`, inside `allocate_entry_id`, the **prose** branch, entered only when `entry_collection` is absent (`append_entry.rs:183`). The params allocator (`augmentation.rs:770-771`) writes neither the mark nor a reservation.

So the census can only see the half the ADR calls safe. **The classification below is corrected from this entry's first revision, and the correction is the more useful half — see the counting-rule note at the end.**

| population | pairs | measurable |
|---|---|---|
| prose-backed (no `entry_collection`) | ~55 | mostly — but **not all**: at least two prose namespaces carry no mark either (`provenance-probe-session-log` W, `response-envelope-session-log` W) |
| params-backed | ~14 | **most carry no mark at all, and several carry one BELOW their live count** |

**The proof that it is blind rather than merely weak.** The ADR's incident 1 — the T-N ledger going from 19 entries to 1 on 2026-08-16 — computes as `32 − 34 ≤ 0`. A *negative* gap. The single incident that motivated the design is invisible to the instrument built to validate it, and it reports clean.

**What makes this an entry rather than a mistake.** `F-5`, written and committed two turns earlier in this same session, states the mechanism exactly: two allocators, the durable mark on the prose path only, a params row with no committed surface unless `index_row` is passed. I recorded that finding, then chose an instrument whose sole input is that mark, and did not notice it could only see one side. The finding predicted the blindness; knowing it prevented nothing. That is `CLAUDE.md` § *Observer Blindness* in its literal form — "every one was committed by an author actively writing about that class" — and it is the reason the section says to build a mechanism rather than resolve to check harder.

**What the census did establish**, because it is not a null result. C3, the falsifying direction, was run and came back: across 53 prose-backed pairs, **zero** entries were written and then lost. Three ids are allocated and absent with no archive companion, and all three are self-documented non-entries — R-148/R-149 a cross-host allocation collision whose content was re-filed as R-177/R-178, GG-10 burned by a reverted write (already a filed, archived bug), and [[knowledge-log-architecture-boundary-session-log:F-1]]/[[knowledge-log-architecture-boundary-session-log:W-1]]/[[knowledge-log-architecture-boundary-session-log:W-2]] reservations consumed by index rows written before their sections, which this very ledger family's `statement-validity-session-log:F-3` is titled after. So the ADR's directional claim survives its falsification attempt.

**But the asymmetry it reads as evidence is partly an artifact of observability.** *"Prose has lost nothing"* is checkable and now checked. *"Params has lost things"* is knowable only from incident memory. The convenience sample cannot be upgraded to a population — not for want of effort, but because the mechanism writes no record on that path.

**Cost if unexamined:** a census reporting 68 of 68 pairs clean would have read as validation of the ADR, while being computed over a population from which every falsifying member is structurally absent. That is the scope law from `CLAUDE.md` § *Testing Discipline* — an assertion over a population that cannot verify a claim about a member — with the population chosen by the instrument rather than by me.

**Consequence for the decision, and it is the useful part.** The remedy creates the missing instrument. An `index_row` is what puts a params id into the allocator's `body_max`, which is the only surviving record for that home — so making `index_row` mandatory is both the durability fix *and* the thing that would make a future census possible at all. § *Observer Blindness* position 3, best shape: the correct path ends in a state where the check exists.

**Status:** open — ADR amended to state the census is unobtainable in principle; the structural argument, verified at the bytes, is now the stronger leg.

**Correction, 2026-09-21, and it is this entry's second lesson.** Turning the census into an indexed probe (`scripts/probe-ledger-entry-loss.py`, `PROBES.md`) produced a **third** count of the same population, and the three do not agree: the original harness yields **64 pairs / 48 artifacts** (`entry_prefix` ∪ high-water), this entry's first revision published **68 / 54**, and the probe returns **69 / 54** — the probe adds five params ledgers that declare no `entry_prefix` (`C`, `BL`, `PV`, `TMR`, `WIN`). Each is the right answer to a different question about what counts as a ledger.

That is `CLAUDE.md` § *Testing Discipline* holding about this very entry: *"one population yielded four defensible numbers inside an hour, each the right answer to a different question — and near enough to each other that no reader would have queried any of them."* 64, 68, 69. **Nobody would have queried any of them, and I published one as the population.**

Two classification claims fell with it. *"8 unmeasurable, all params-backed"* is false of every enumeration — at least two of the unmeasurable namespaces are **prose**. And *"3 carry a mark below their live count"* is **4**, the fourth being prose: `issue-clusters` holds `entry_high_water_IC: 23` (`:16`) against `| IC-24 |` (`:377`), an index-table row that the allocator's `body_claimed_indices` counts and `link_scan`'s `def_re` does not. So the clean params-versus-prose split this entry drew is an artifact of one counting rule, not a property of the population.

**The remedy is the probe, not a corrected number.** Figures are deliberately given as approximations above; run `python3 scripts/probe-ledger-entry-loss.py` and read the classification, which states its own counting rule and refuses to let an all-zero result read as "nothing was lost".

And one premise of that work was wrong: the original census harness did **not** die in a scratchpad. It survived, was re-run at `96e4498d` beside the new probe, and is what made the three-way disagreement visible instead of a silent divergence.

## Closed

Swept 2026-12-17 (D16). The probe the entry asked for exists: docs/boxes/runtime/probes/files/2026-11-26-did-a-ledger-lose-entries-ids-allocated-against-entries/probe-ledger-entry-loss.py (509864199, f318bc2ab). Its probe entry states its blindness to params-backed ledgers.
