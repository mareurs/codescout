---
kind: entry
status: done
title: I wrote a timing verdict that was true by construction — the trigger call is always the first opportunity
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-34 — I wrote a timing verdict that was true by construction — the trigger call is always the first opportunity

**Observed:** 2026-08-27, guide-injection use study. I authored the measurement
rubric (`docs/evals/data/2026-08-27-guide-injection/rubric-BRIEF.md`) that ten
subagents executed verbatim.

**When:** Writing M2 (timing). I defined `timing_verdict: LATE` as
`first_opportunity_turn < turn_index`, where `first_opportunity_turn` is the first
assistant turn containing a tool call of the class the guide governs.

**Expected:** A verdict that discriminates well-timed from late injections.

**Got:** A verdict that is **true by construction for every push injection**. The
triggering `tool_use` sits on assistant turn *N*; the `tool_result` carrying the
injection lands at *N+1*. So the trigger call is *itself* the first opportunity and
always precedes the injection by one turn. Every one of the 81 injections scored
`LATE`, including `symbol-navigation` firing on a session's **first** symbol call —
the earliest arrival physically possible.

Caught by OPUS-4, unprompted, in its own result: *"`LATE` is structurally forced
for push injections — the trigger call is itself the first opportunity."* OPUS-5
independently reported the same and recorded raw numbers so the verdict could be
flipped downstream.

**Probable cause:** I derived the rule from the *concept* (did the session need
this before it arrived?) without tracing the mechanism that generates the two
numbers. The rule reads as a discriminator and is arithmetic on a quantity the
injection itself produces.

**Workaround:** Recomputed in aggregation from components the agents did record:
`gap = turn_index − first_opportunity_turn`; **gap ≤ 1** = arrived at first
contact, **gap > 1** = genuinely late by that many turns. Corrected figures: 11%
at first contact, 89% genuinely late, median lateness 320 turns. Added
`TRIGGER_ONLY` (`opportunities_after == 0`, 51%) as the complementary measure —
proposed by SONNET-2, also unprompted.

**Severity:** med — no wrong number was published (the aggregate was recomputed
before any report), but the defect was in a rubric ten agents had already
executed, and it was caught downstream rather than at authoring.

**Status:** fixed-verified — corrected in aggregation; the corrected rule and its
rationale are recorded in the eval doc and in the bug file's measured section.

**Valid:** dated 2026-08-27

Describes the rubric as authored on that date; the corrected rule is what the
published figures use.

**Rests on:** the ordering of `tool_use` and `tool_result` in Claude Code
transcripts — the trigger necessarily precedes the injection it causes.

**Kin:** `reconnaissance-patterns:R-5` — *a check that is computed from the thing
it judges cannot fail; treat its green as unmeasured.* This is that law applied to
a metric rather than to a gate, and it fired in the rubric of the person who had
loaded the law earlier the same session.

**Index row:** | F-34 | I wrote a timing verdict that was true by construction — the trigger call is always the first opportunity | fixed-verified |
