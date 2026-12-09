---
kind: entry
status: done
title: 'Measuring the property the incumbent cannot have: parent over-delivery 2 to 0, subagent delivery intact'
closed: 2026-09-14
created: 2026-09-14
entry_kind: win
status_since: 2026-09-14
archived: 2026-12-01
---

## W-3 — Measuring the property the incumbent cannot have: parent over-delivery 2 to 0, subagent delivery intact

**Observed:** 2026-09-14, the replacement experiment `context-injection-session-log:F-6`
called for. [[knowledge-log-context-injection-session-log:F-6]] established that subagent *delivery* is already handled by the shipped
`guide_rearm` path and that this feature's remaining value was **precision**, unmeasured.
This measures it.

**Pattern:** When a mechanism's obvious benefit turns out to be already provided by
something else, do not defend the mechanism — find the property the incumbent **cannot
have by construction**, and measure that instead. `guide_rearm` is a broadcast *reset*
carrying no identity, so *restoring a principal to its own prior state* is the one thing
it can never do. That is where the difference had to be if one existed.

**Design that made it discriminate.** The observable had to be a topic the PARENT holds
that the SUBAGENT will not re-trigger — otherwise the subagent re-consumes it, re-marks
it, and both arms look identical. Subagents were therefore restricted to a single `grep`
and explicitly forbidden from touching `doc`, while the parent's observable was a
librarian guide section keyed to one exact `doc(find)` call shape.

**Result.** Identical parent call, before and after one subagent dispatch, from a
verified-silent baseline:

| arm | stamp hook | parent re-deliveries |
|---|---|---|
| 1 | off | **2** — the entire `tracker-conventions` body, then `librarian § Filter Syntax` |
| 2 | on | **0**, and again **0** after a second dispatch |

And the other half, which is what stops this being a trade: under the stamp the subagent
**still received** `project-activation-bootstrap`. Parent over-delivery removed, subagent
delivery preserved.

**Counterfactual:** without the park/restore map, every subagent dispatch wipes the
parent's delivered-set and the parent re-pays it one guide section per call — a full
guide body was ~50 KB in the arm measured, and it took two calls to drain a single
dispatch. On a session that fans out to several subagents, that is the parent's context
window being re-filled with text it already holds, repeatedly, invisibly. `guide_rearm`
cannot avoid it: it has no identity to scope the reset to.

**Confirming data points:**
1. This session — 2 → 0 re-deliveries, stable across two dispatches, subagent delivery
   intact.
2. **The concurrency half, measured 2026-09-14 against the SHIPPED hook** (claude-plugins
   `de7d16a`, released as 1.20.9 and registered via `/reload-plugins`) rather than the
   disposable prototype. Same call shape, same protocol: three identical parent
   `doc(find)` calls with the 2nd and 3rd byte-identical and silent, then **two subagents
   dispatched concurrently in one message**, then the identical call again.
   **0 re-deliveries**, and 0 again on a repeat. Both subagents independently received
   `project-activation-bootstrap` (~2.4 KB and ~2.6 KB), so neither suppressed the other.

   **A positive control was necessary and is what makes that 0 a measurement.** A frozen
   or broken ledger returns silence too, and would have read as a clean result. So the
   same turn issued `doc(action="event_list")`, a surface not yet touched this session:
   `librarian § doc — Event Log` arrived fresh. The parent's ledger was demonstrably still
   *capable* of delivering while declining to re-deliver.

   **What the subagent side does NOT show, and the distinction is [[knowledge-log-context-injection-session-log:F-6]]'s whole lesson.**
   Both probes receiving their own guides is equally what `guide_rearm` produces — it
   re-arms per `(pid, agent_id)` on SubagentStart, so two subagents get two fresh ledgers
   with or without this feature. That observable is a consistency check, not evidence.
   **Only the parent's return leg discriminates**, because restoring a principal to its
   own prior state is the thing a broadcast reset cannot do by construction.

**Impact:** high — it converts the ADR's justification from an argument into a
measurement, after [[knowledge-log-context-injection-session-log:F-6]] had correctly demoted the previous one.

3. **Re-derived after a rebuild, and it CONFIRMED** — published because a confirmation is
   a denominator (`CLAUDE.md` § *Testing Discipline*: instrument the doubt, and when a
   re-derivation confirms, say so). Datapoints 1 and 2 were taken against a server process
   that no longer exists; the operator then rebuilt and `/mcp`-reconnected onto a HEAD that
   had moved well past mine, including `a13b31c6`, which touched `src/server.rs` by +114
   lines. Checked rather than assumed: all three of my commits are still ancestors of HEAD,
   that commit's diff mentions **zero** of `adopt_request_conversation` / `parked_ledgers`
   / `principal_from_arguments` / `base_ledger_key`, the strip is still wired at
   `src/server.rs:1259`, and the binary postdates HEAD. One dispatch against the rebuilt
   stack: **0 parent re-deliveries**, subagent received its own
   `project-activation-bootstrap`.

   Incidental confirmation of a documented claim nothing here set out to test: **the ledger
   survived the `/mcp` reconnect**. The repeated parent call came back silent with no
   re-drain needed, and only the session-opening topic re-armed — which is exactly what
   the keyed tier promises in `get_guide("workspace-state")` § *Per-session state reset*.

**Promote-when:** — **met 2026-09-14.** Both halves are measured against the shipped
hook, so the ADR's Consequences may state the benefit in observed terms. What remains
unmeasured is the *shape of the curve*: 1 dispatch and 2 concurrent dispatches both cost
the parent 0, and no run has probed where, if anywhere, that stops holding.

**Status:** validated — single work-stream datapoint, both directions checked.

**Valid:** dated 2026-09-14

**Rests on:** for datapoint 1, a disposable prototype hook scoped to one session id, whose
own behaviour was controlled separately (stamps for an agent in this session; emits
nothing for the parent or another session). One honest gap in arm 1: my own `sleep` ran
concurrently with the subagent, so I cannot say whether the subagent's call or mine
drained the re-arm request. It does not affect the outcome — either drain clears the
shared ledger, which is what arm 1 observed — but the attribution is unestablished and the
run should not be cited as showing *which* call drains.

For datapoint 2, the shipped hook, and **no codescout call was made by the parent between
dispatch and measurement** — the specific confound arm 1 carried. Its control arm is
**historical, not simultaneous**: the "stamp off → 2 re-deliveries" figure comes from arm 1
earlier the same session, under the same call shape and baseline protocol but with one
dispatch rather than two. A within-session A/B would need the hook unregistered and the
plugin reloaded mid-measurement; it was judged not worth disturbing a live deployment,
and that is a judgement rather than a finding.

**Index row:** | W-3 | 2026-09-14 | high | when the obvious benefit is already provided, measure the property the incumbent cannot have by construction | the ADR's justification would have stayed an argument after F-6 demoted it, with the real benefit unmeasured and unclaimable | validated |
