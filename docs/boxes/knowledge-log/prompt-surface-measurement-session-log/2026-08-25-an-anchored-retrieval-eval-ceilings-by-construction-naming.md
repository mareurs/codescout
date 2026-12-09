---
kind: entry
status: promoted
title: An anchored retrieval eval ceilings by construction — naming the target supplies the doubt that real failures lack
closed: 2026-08-25
created: 2026-08-25
entry_kind: win
status_since: 2026-08-25
archived: 2026-12-01
---

## W-12 — An anchored retrieval eval ceilings by construction — naming the target supplies the doubt that real failures lack

**Valid:** invariant

**Observed:** 2026-08-25. Two independent evidence sweeps (curated trackers; raw
session transcripts) run to answer "why can the hidden-info eval not produce a
failing arm?"

**Pattern:** Before building a retrieval eval, ask whether the prompt **names the
target**. An *anchored* task — one whose prompt states what to find — hands the
agent the one thing missing in every real failure: the doubt that sends it looking.
Anchored evals therefore measure a capability that was never the bottleneck, and
they saturate.

**Counterfactual — this exact harness was already built on this machine and already
saturated.** `docs/trackers/bistriceanu/raw/WhatsApp Chat with Bistriceanu.txt:713-899`:
the operator asked for a needle-in-a-haystack harness; a needle was drawn by
`/dev/urandom` from a 60-candidate pool, the key sealed, five blind subagents given
byte-identical prompts. Result at `WA:891-899` — **5/5 exact** on name + value +
`path:line`, **0** line-number drift under a rule where off-by-one counts as a miss,
**5/5 said CERTAIN and 5/5 were right**, mean **5.8 tool calls**, ~30 s each. The
conclusion recorded at the time (`WA:855-858`, `WA:900-906`): *"I never failed to
find `path_security.rs`. I never looked… **Retrieval is healthy; triggering
retrieval is what's broken.** … **Suspicion is the scarce resource, not
capability.**"* We spent $8.28 rediscovering it.

**Confirming data points:**

1. **The failure population is the inverse of what we score.** 51 failures
   reconstructed with file+line citations across four sessions on two machines:
   **36 confident wrong answers** vs **4 pure misses** (~9:1); 8 of the 36 are
   confident wrong *absence* claims. Our eval's primary signal is **recall**, which
   measures misses — the 8% case.
2. **Self-review detects nothing.** Of the 51: 22 caught by execution, 12 by the
   human operator, 10 by an external reviewer, 6 by a subagent, 1 by CI, and
   **0 by unaided self-review**. Corroborated by three independent in-transcript
   tallies made at the time (`WA:958-968`: 10 corrections — 4 user pushback,
   6 execution, 0 self-review; `WA:671`: 6 errors, 0 self-review).
   Mechanism, `WA:970-978`: *"Re-reading my own text produces no new signal — it
   reads exactly as convincing the second time, because it was generated from the
   same wrong belief that would have to be the thing under suspicion."*
3. **Anchoring explains [[knowledge-log-prompt-surface-measurement-session-log:W-11]]'s "no discriminating middle" mechanically.**
   Anchored + findable = ceiling (round 7: recall 1.0000 in 11 of 12 runs, band-C
   recall 1.0000 in 11 of 12). Anchored + unfindable = floor (pre-repair band C:
   twelve agents unanimously and *correctly* declined). There is no middle inside
   the anchored paradigm, so no negative test can be designed there.
4. **The unreachable needle is not a retrieval problem at all.** `FB:10257`
   (`KT-13`): the missed fact was **fifteen lines below the constant the agent was
   editing, in a file it had already read** — *"I was reading for the FK ordering
   claim I'd come to fix, not for what the file already knew."* No retrieval eval
   can produce this.
5. **The repo diagnosed the same shape once before, in a different eval.** The
   reconnaissance eval's P5 traps saturated at 100% for every arm *"because the
   production artifact was named in the prompt and one small file away"*, with a
   follow-up filed to *"redesign instrument traps with the artifact unnamed and the
   check costly"*. The lesson did not transfer because it was filed against that
   instrument rather than against eval design generally — which is why this entry
   is promoted to `eval-design`, not to the hidden-info stream.

**The one intervention with a measured positive effect** was a scoring change, not a
rule or a hook: requiring each claim to carry `CERTAIN`/`UNCERTAIN` **plus its
justification**. All five searchers then double-verified through independent means,
unprompted (`WA:872-876`). Rationale, `WA:984`: *"it doesn't depend on suspecting
anything — it attaches the check to the act of asserting, which is the one moment
the failure is guaranteed to be present."* Contrast `R-104`, where knowing the rule
prevented nothing: three instances were committed in a session that had read the
entry in full and quoted it back.

**Impact:** high — it invalidates the design of the current eval, and it is the
reason the $40.14 phase-2 run was not spent.

**Promote-when:** fired immediately. Promoted to memory `eval-design` on
2026-08-25 as the anchoring rule; this entry keeps the evidence.

**Status:** promoted-to-permanent-docs

**Promoted to:** codescout memory `eval-design` (the anchoring rule)

**Index row:** | W-12 | An anchored retrieval eval ceilings by construction — naming the target supplies the doubt | promoted-to-permanent-docs |
