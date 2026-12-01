---
kind: entry
status: done
title: Scouting the sink, not just the subsystem, inverted two of three design recommendations
closed: 2026-09-14
created: 2026-09-14
entry_kind: win
status_since: 2026-09-14
archived: 2026-12-01
---

## W-1 — Scouting the sink, not just the subsystem, inverted two of three design recommendations

**Observed:** 2026-09-14, architecture review of automatic context injection — asked to
design how a subagent (thin context, shares its parent's `CLAUDE_CODE_SESSION_ID`) should
be served guidance. Read-only design work, no dispatch and no edit pending, which is
exactly when scouting feels skippable.

**Pattern:** Before recommending a mechanism, scout the **two ends** of it — the place the
data would come from, and the place it would have to be accepted. Reading only the
subsystem being redesigned (`src/engines/`) answers "where does this plug in?" and leaves
"can the value physically get there?" unasked, which is the half an architecture
recommendation is graded on.

Three shapes surfaced that no amount of reading `src/engines/` would have produced:

1. **`GuideRearmInbox::poll(&self) -> Vec<String>`** (`src/tools/guide_rearm.rs`). Its
   files are named per `(server_pid, agent_id)` — deliberately, to defeat a race the
   sibling snapshot mechanism already lost — and the return type drops the `agent_id`. The
   identity the whole design needs exists one layer down and is discarded at a signature.
2. **`deny_unknown_fields` at 42 sites across 17 files**, concentrated in the librarian
   tools. Any scheme that smuggles a principal id through tool `arguments` is rejected by
   precisely the tools the design most needs, unless stripped at the edge first.
3. **A PreToolUse hook CAN rewrite tool input here** — `explore-inject.mjs:135` uses
   `hookSpecificOutput.updatedInput` in production, in the companion plugin. Observed
   capability, not a documentation claim.

**Counterfactual:** Two of the three recommendations I was about to make were wrong, in
opposite directions, and neither would have failed loudly.

- Without (1)+(2): the natural proposal is *"restore `agent_id` in `poll`, key a ledger per
  principal, and have the companion inject the id into tool arguments."* That reads as
  correct. It fails twice: the re-arm is a **broadcast** with no per-call binding, so under
  concurrent subagent dispatch — which this project's own instructions encourage — no stack
  or last-writer scheme can be right, not merely mistuned; and the injection is refused by
  the `deny_unknown_fields` tools, surfacing as a deserialization error *inside a librarian
  tool*, i.e. attributed to the tool rather than to the design that caused it.
- Without (3), the error runs the other way: I would have recorded input-rewriting as
  unavailable and dropped the one option that is buildable today without an upstream
  dependency. A wrongly-closed option leaves no artifact at all — nobody re-opens a door
  they were told was locked.

Concretely: an ADR would have been written, reviewed and agreed, and the first librarian
tool call under it would have failed. Cost is not a retry — it is a design decision taken
on a false premise and then defended.

**Confirming data points:**
1. This session — three shapes, two of which inverted a recommendation before it was
   written.
2. Pending: any future design pass where the *source* and the *sink* of a proposed value
   live in different subsystems.

**Impact:** high — the class is architectural recommendations, not edits. `codescout:R-19`
already says asserting a checkable fact is not Q&A; this extends it to the mechanism a
recommendation *rests on*, which is checkable the same way and is not read as an assertion
because it is phrased as a proposal.

**Promote-when:** a second design pass where scouting the sink (not the subsystem under
design) falsifies a recommendation. At 2 datapoints, promote to the reconnaissance skill's
*When to Use* as: *"Before recommending a mechanism, scout where the value must be
ACCEPTED, not only where it is produced."*

**Status:** validated — single datapoint, both inversions caught before the review was
delivered.

**Valid:** dated 2026-09-14

**Rests on:** the three readings above being current at this instant on a shared checkout.
(1) and (3) are signatures and a live call site and are stable; (2) is a count and decays —
re-derive it rather than citing 42.

**Index row:** | W-1 | 2026-09-14 | high | scout the SINK a proposed value must be accepted at, not only the subsystem under design | an ADR would have shipped on a mechanism the `deny_unknown_fields` librarian tools reject, and the one option buildable today would have been wrongly recorded as unavailable | validated |
