---
kind: entry
status: promoted
title: Capturing the mechanism killed an axis that two outcome-comparisons got wrong
closed: 2026-12-17
created: 2026-08-27
entry_kind: win
log:
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## W-26 — Capturing the mechanism killed an axis that two outcome-comparisons got wrong

**Valid:** invariant

**Observed:** 2026-08-27, resuming the thinking-token investigation. The filed issue
had already named its own next step — *"log the forwarded `thinking` object … for one
`json` and one `stream-json` request. That single observation confirms or kills it."*
It was the right instruction and it had not been followed, because two rounds of
outcome-comparison had each produced a confident axis instead.

**Pattern:** When an investigation has produced an **axis** ("A differs from B") but
no **mechanism**, capture the mechanism before designing another comparison. A
comparison establishes that two groups differ. It never establishes which knob names
the group — the knob is supplied by the investigator, from whatever varied most
visibly between the groups they happened to select.

**What the capture cost and what it returned:** a ~90-line recording shim in front of
the proxy, ~20 minutes. It showed both arms send `thinking: {"type": "adaptive"}` with
no `display` and `stream: true` — so the client never sets `display` (killing the
hypothesis), and `--output-format` never reaches the wire at all (killing the axis).
Two claims, one observation, no statistics.

**Counterfactual:** The issue's preferred fix was *"force `display: \"summarized\"`
even when the client set it explicitly, behind a config flag."* Implemented, it would
have been a behaviour change to a shared observability proxy — one all three CC
profiles route through — that **overrides nothing**, because no client on this machine
sets `display`. It would have shipped green, changed no measurement, and left a
permanent flag documenting a client behaviour that does not exist. The alternative fix
was re-shaping the harness adapter to `stream-json`, changing an eval condition to
correct a wire difference that is not there.

**Second-order:** the capture also falsified the *symptom*. Six session-id-matched
runs across shim/no-shim and sonnet/opus all logged non-empty thinking (212–345
chars). Neither the mechanism nor the effect survived contact with direct
measurement — and only the mechanism check could have told me which.

**Confirming data points:**
1. This session — hypothesis and axis both killed by one request capture, after two
   comparison rounds each produced a wrong axis (`bug-fix-session-log` peer entry
   [[knowledge-log-prompt-surface-measurement-session-log:F-37]]; this log's [[knowledge-log-prompt-surface-measurement-session-log:F-38]]).
2. [[knowledge-log-prompt-surface-measurement-session-log:F-38]] itself — an axis ("harness vs manual probe") produced by a selection the
   investigator never validated.
3. **[[knowledge-log-prompt-surface-measurement-session-log:F-41]], ninety minutes after this entry was written** — I concluded "semantic search
   doesn't find these" from a single *filtered* query and published it to the user. The
   unfiltered control refuted it immediately. The promote-when criterion below has
   therefore fired: three datapoints, the third against my own report rather than a
   third-party system.

**Impact:** high — prevented a no-op behaviour change to shared infrastructure, and
converted an open bug into a `zombie` with its residue named.

**Promote-when:** a third investigation reaches a wrong axis by outcome-comparison
where a mechanism capture was available and cheap. At three datapoints, promote to
CLAUDE.md as *"Before running another comparison, ask whether the mechanism can be
observed directly — and if it can, observe it first."*

**Status:** promote-when FIRED 2026-08-27 at three datapoints ([[knowledge-log-prompt-surface-measurement-session-log:F-37]], [[knowledge-log-prompt-surface-measurement-session-log:F-38]], [[knowledge-log-prompt-surface-measurement-session-log:F-41]]), then
**amended the same day by [[knowledge-log-prompt-surface-measurement-session-log:F-42]]**. The rule survives and gains a required clause:

> Before running another comparison, ask whether the mechanism can be observed directly —
> and if it can, observe it first, **in the population the claim generalises to**. Before
> believing a filtered query's result, re-run it unfiltered.

[[knowledge-log-prompt-surface-measurement-session-log:F-42]] is the counter-example that makes the clause necessary: I *did* capture the mechanism,
and still refuted a true hypothesis, because I sampled manual runs under a rich profile as
a stand-in for harness runs under an empty one. A mechanism capture inherits the sampling
problem whole — and it is quieter than a bad comparison, because a comparison at least
looks like it needs a control group while a capture looks self-evidently authoritative.

Awaiting promotion to CLAUDE.md in the amended form.

**Index row:** | W-26 | Capturing the mechanism killed an axis that two outcome-comparisons got wrong | validated |

## Closed

**Promoted to:** docs/conventions/testing-discipline.md
