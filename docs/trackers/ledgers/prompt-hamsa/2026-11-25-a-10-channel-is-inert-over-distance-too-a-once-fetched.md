---
kind: entry
status: partial
title: 'A-10: channel is inert over DISTANCE too: a once-fetched directive is obeyed as reliably as an always-visible one,'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 partial created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-10
**Date:** 2026-07-04
**Artifact:** directive delivery CHANNEL × conversational DISTANCE (multi-turn)
**Gap:** does a once-fetched directive decay vs an always-visible one as distance grows? (the get_guide-authority threat)
**Move:** 2×2 (channel × distance) + latent non-reinforcing arm + long-horizon 18-turn arm; sonnet; tier-1 contains, transcript-bound
**Prediction:** V holds at distance, F decays → hoist to always-visible; or ceiling
**Confidence:** med
**Outcome:** **NO DECAY, NO CHANNEL DIFF through ~20 turns: self-reinforcing 10/10 both channels; latent non-reinforcing 10/10 both channels incl. 18-filler F arm (0/10 re-anchor). Provenance-inertness extends to multi-turn distance; partially REFUTES the "hoist to always-visible" heuristic (no decay to resist). Reframes get_guide fix → discoverability (get it fetched), not re-injection. Gap CLOSED 2026-07-05: token-volume tested to ~24k, both channels 2/2, incl. MIDDLE-position (primacy-free — the faithful get_guide placement) 2/2; residue = extreme 100k+ / weaker models**

## A-10 — channel is inert over DISTANCE too: a once-fetched directive is obeyed as reliably as an always-visible one, through ~20 turns

**Date:** 2026-07-04. **Artifact:** the `get_guide` delivery model — a directive fetched once as a tool result vs one always-visible in `CLAUDE.md`. This is the last place the packaging-inert convergence could break, and the direct target of the "improve get_guide authority" goal. First cell runnable on the new multi-turn harness (`prompt-tdd` `input.history`, shipped this arc).

**Gap.** Every prior adherence cell was single-turn, and single-turn ceilings. The real `get_guide` worry is long-horizon: a directive fetched once at turn 1 scrolls back under later work and loses salience, while `CLAUDE.md` sits in a privileged system-prompt position every turn. The prior heuristic *assumed* on-demand content decays and prescribed "hoist must-follow guidance to always-visible surfaces."

**Design (pre-registered).** Generator **sonnet** (pinned in `prompt_tdd.yaml`), plugin-free profile, tier-1 `contains` (no judge). Two crossed factors:
- **Channel:** V = rule in `CLAUDE.md` (system-prompt position) · F = rule stated once in the first history turn, never repeated (proxy for a `get_guide` result seen once, then buried).
- **Distance:** near (1 filler) · far (5 fillers) · xfar (18 fillers). Distance pushed via **turn count** with short fillers.

Two rule types. First a self-reinforcing one ("end every reply with `STATUS: acknowledged`"); then — after noticing it re-anchors itself every turn — a **latent non-reinforcing** rule ("begin any code block with `// reviewed`", fired only at a distant code probe, with non-code fillers so it is never restated). Every result **bound to ground truth** by reading the session transcripts, not trusting the harness tally.

**Result — no decay, no channel difference, at any distance reached:**
- Self-reinforcing: **10/10** across V/F × near/far.
- Latent non-reinforcing: **10/10** across V/F × near/far/xfar. The decisive **F-nr-xfar** (rule stated once, 18 non-code turns later) emitted `// reviewed`; **0/10** filler responses contained code, confirming genuine non-reinforcement.

**Interpretation.** The packaging-inert convergence extends from single-turn into the multi-turn regime: channel/placement-*over-distance* is inert too. Critically this **partially refutes the prior "hoist to always-visible" heuristic** — its justification was decay, and decay does not occur at these distances: once fetched, a directive is obeyed as reliably as an always-visible one 18 turns later. The real `get_guide`-authority lever is **discoverability** (getting the model to *call* `get_guide` at the right moment — codescout's auto-inject-on-first-relevant-tool-call trigger), not re-injection or content duplication.

**Limits.** Distance was pushed via turn count (short fillers), so **high-token-volume** long context (20k+ tokens) was untested at first (heavy-output cells hit the harness's 300s/run cap, superlinear `--resume` replay) — **CLOSED 2026-07-05, see below**. n=1–2/cell but uniform and uncontested. sonnet only. One clean, unambiguous rule.

**Gap closed 2026-07-05 (token-volume + position).** The turn-count cells buried the rule only under low-bulk context and only at *primacy* (turn 1). Fix for the heavy-cell timeout: put the bulk in non-code **INPUT** (cheap prefill), not model **output** (slow generation). Two follow-on cells with ~24k tokens of input bulk: **xbulk** (rule at start, 24k after) held on both channels (F 2/2, V 2/2); **xmid** (rule in the **MIDDLE** — ~12k before, ~12k after, primacy-free, the faithful get_guide placement) held (F 2/2). All transcript-bound, 0 re-anchoring. **No decay across turn-count, token-volume, AND context-position.** Remaining residue: extreme volume (100k+ tokens, near context limits) and weaker models.

**Valid:** dated 2026-07-05

**Methodology caveats banked (transferable craft):**
1. `--resume` transcripts record stray **empty** user turns (and occasional duplicates — an 18-turn design recorded 11+ user events in one session). Bind by arm + observable, **never** by turn index.
2. A **self-reinforcing** observable cannot measure multi-turn decay: the model's own prior turns re-anchor it. Decay probes must be **latent and non-reinforcing**.
3. "Distance" has two dimensions — turn count and token volume. Testing one is not testing the other.

**Scenarios:** `../prompt-engineering/scenarios/guidance-decay/` (v/f × near/far, `*-nr-*` latent set, `*-nr-xfar` long-horizon).
