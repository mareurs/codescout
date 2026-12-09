---
kind: entry
status: done
title: A real number attached to the wrong subject — five instances in one session
closed: 2026-08-25
created: 2026-08-25
entry_kind: win
status_since: 2026-08-25
archived: 2026-12-01
---

## W-10 — A real number attached to the wrong subject — five instances in one session

**Valid:** invariant

**Observed:** 2026-08-25, across a single day of eval work. Five separate incidents, all the
same shape, three of them mine and two in code I commissioned.

| # | The number | What it actually described | How it was caught |
|---|---|---|---|
| 1 | `run()` at `surface_lib.py:427` | a line offset in a **JSON buffer**, not the source file (203 lines) | the implementer verified the citation against source |
| 2 | file length ≤30 at 27 files / 11 of 12 sites *(earlier round)* | a working tree with a **live mutation** applied | the implementer re-applied the mutation to prove attribution |
| 3 | `FAIL(no-findings-block)` ×2 | a **CLI error envelope**, not a model answer — the run never happened | reading the response body after the score looked wrong |
| 4 | `main-cs/hidden-cs.log: VERDICT PASS` | the last line of an **alphabetical concatenation**, not the file that changed | `runs: 2` makes a third verdict *impossible*, not merely odd |
| 5 | "your live profiles are fine" | a streamed **`init` envelope**, which proves the CLI started, not that it succeeded | probing again and reading the terminal `result` object |

**Pattern:** the failure is never a wrong number. In all five the number was real, correctly
computed, and correctly reported — *about something other than what the claim was about*.
That is why none of them errored, and why four of the five looked entirely plausible.

**What actually catches it**, in the order these were caught:

1. **A domain constraint that makes the value impossible, not merely surprising.** `runs: 2`
   means a third verdict cannot exist. Impossible beats implausible as a trigger, because
   implausible values get rationalised and impossible ones do not.
2. **Asking what surface the number came from**, separately from whether it looks right. A
   `symbols` response carries source ranges *and* is stored in a buffer with its own line
   numbers; a Claude Code run emits an `init` envelope *and* a `result` envelope. Both
   coordinate systems are present, formatted alike, and unlabelled.
3. **Re-deriving through a second, independent path.** Every substantive pilot claim was
   computed by `gates.py` reading the logs directly, which is why incident 4 cost nothing.

**Counterfactual, incident 3 specifically:** `hidden-cs` scored f1 0.8138 and
`hidden-native` would have entered the aggregate as 0.0 twice. Gate 4 asks for a ≥ 0.10
separation; it would have read **0.82** and passed triumphantly on an arm that never made an
API call. Gate 1 would have failed, and gate 1's documented remedy is *tune the fixture* —
i.e. make the task easier because the arm "found nothing". The eval would have published a
codescout landslide manufactured entirely by an expired OAuth token.

**The structural defence, and it is cheap:** route every number a decision rests on through
**one audited instrument**, and never read one off whatever surface is nearest. That is what
`gates.py` is for, and it is why incident 4 was an anecdote rather than a retraction.

**Confirming data points:** five, above, in one session. Incidents 1 and 4 were mine;
2 and 3 were in commissioned code; 5 was my own reporting of someone else's system.

**Promote-when:** already met — five datapoints in a day. **Promote to codescout memory
`eval-design`** as a named class, and to the reconnaissance skill's Phase 2, whose current
wording ("compare plan to reality") does not cover *"the number is right and the subject is
wrong"*. The check to add: **name the surface the number came from before you use it.**

**Status:** validated — five independent instances, each verified at the bytes.

**Rests on:** [[T-27]] (incident 1), [[W-5]] (incident 2),
`docs/issues/archive/2026-08-25-checker-scores-cli-error-as-content-failure.md` (incident 3).

**Index row:** | W-10 | A real number attached to the wrong subject — five instances in one session | validated |
