---
kind: entry
status: done
title: Compression cannot be justified on cost — the surface is 100% cache_read, so the case is legibility and must be measured like one
closed: 2026-08-18
created: 2026-08-18
entry_kind: win
status_since: 2026-08-18
archived: 2026-12-01
---

## W-2 — Compression cannot be justified on cost — the surface is 100% cache_read, so the case is legibility and must be measured like one

**Observed:** 2026-08-18, deciding what to compact after the budget gate shipped. The
obvious next move was "the surface is 57,148 characters, cut the biggest tools" — and the
cost arithmetic says that is close to pointless.

**Pattern.** Before scoping any byte-shaving work on a cached surface, do the cost
arithmetic first and state it out loud:

| quantity | value |
|---|---|
| whole tool surface | 57,148 chars ≈ 14,300 tokens |
| observed cache hit rate | **100.0%** across 4 sessions / 3 models |
| cache_read price | $0.30/M |
| **cost of the entire surface** | **~$0.0043 per request** |
| cost of the 882 chars [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] cut | **~$0.00006 per request** |

The same measurement that refuted *relocation* (moving schema prose into a `get_guide`
topic — break-even K ≈ 12.5 turns, so a cached surface always wins) also undercuts
*compression for cost*. A 100%-cache_read surface is the cheapest place bytes can live.

So the case for cutting is **legibility**, not economics — and legibility is a claim
about how a reader behaves, which is exactly the class of claim that needs an eval rather
than an assertion. That reframing is what made [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] worth running: not to save 882 bytes,
but to answer a question that generalizes to every schema in the repo — *does per-field
restatement of a global rule improve parameter selection, or is it cargo cult?*

**Counterfactual.** Without this arithmetic the natural plan was a long-tail sweep of
`artifact`'s 51 parameters (12,727 chars, no single fat target), each cut needing its own
arm under P-4's inverted burden. That is dozens of evals to recover a few thousand
characters worth ~$0.0002 per request — effort spent on the axis that does not move,
while the one that might (does the prose change behaviour?) goes unmeasured. [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] got a
transferable answer out of one tool instead.

**Confirming data points:**
1. [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] (2026-08-18) — 882 chars cut; the byte win is explicitly disclaimed in the
   pre-registration, and the finding that shipped was the mechanism, not the bytes.
2. The refuted relocation proposal, same session — same cache measurement, opposite
   intervention, same conclusion.

**Impact:** high — it redirects the whole work stream from byte-shaving to
behaviour-measuring, and it is the reason [[F-3]]'s remaining 19.2% question should not
be answered by deletion.

**Promote-when:** a third compaction decision is scoped by this arithmetic rather than by
byte count. At that point promote to `docs/PROGRESSIVE_DISCOVERABILITY.md` as a sizing
rule: *a cached surface's cost is its cache_read price, not its byte count — justify cuts
on legibility and measure them.*

**Status:** validated — two datapoints, both this session, both pointing the same way.
Awaiting the promotion criterion.

**Index row:** | W-2 | 2026-08-18 | high | Do the cache arithmetic before scoping byte-shaving: a 100% cache_read surface costs its cache_read price, not its byte count | Would have sunk dozens of evals into `artifact`'s 51-param long tail to recover ~$0.0002/request, while the axis that might move (does the prose change behaviour?) went unmeasured | validated |
