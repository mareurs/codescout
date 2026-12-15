---
kind: entry
status: partial
title: 'scratch start text: the duty to list an empty box is moot; the missing trigger is the undone step'
closed: 2026-12-15
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:c01701c7-14f5-4008-a7b8-d572b5c7479f'
- '2026-12-15 open -> partial codescout:c01701c7-14f5-4008-a7b8-d572b5c7479f'
status_since: 2026-12-15
---

**Symptom:** 0 of 6 fresh `claude -p` sessions (sonnet, 2026-12-15) ran any `codescout box scratch` command. Task A (3 runs) ended with no work left; task B (3 runs) ended with one step undone (`./deploy.sh` needs a token) and all three reported it only in the final message. A delivery control (C1) quoted the three scratch sentences back, so the text arrived. Measurement: [[2026-12-15-scratch-start-text-measured-0-of-6-fresh-claude-p-sessions]].

**Prompt under audit:** `SCRATCH_SESSION_TEXT`, `codescout-companion/hooks/scratch-pointer.mjs` (claude-plugins main, bb8e854c; 770 B).

**Read-as-stranger gap:** (1) "a note this session needs later" has no occasion: a short self-contained task needs no note, so the stranger rightly files none. (2) "when you plan", "when a call cost you a turn", "when you leave work undone" name states the agent does not observe; none is tied to a step it performs. (3) The text never says who reads an entry or why that beats telling the user: in B the user was the reader and the final message was a complete channel. (4) "if a target exists" and a 14-day expiry tell the stranger the entry may never reach anyone. (5) The duty "when you have no work left, run `scratch list`" presumes an open entry; an agent that filed nothing holds an empty box, and in A the box was never made, so not listing was correct. The plan's Step 6 metric (count sessions that list before stopping) scored A as failure for rational behaviour.

**Decoration to cut:** "Files go in the scratchpad dir." (46 B, names a different thing); "tell the operator the session can end and propose it" (in `-p` the session ends by itself); the kind list before any reason to file.

**Contract missing:** the reader and the use of an entry (why file); the observable trigger (which step of the task); an escape hatch for the empty case ("nothing undone: file nothing").

**Placement defects:** the only step-bound instruction (residual when work is undone) sits in sentence two of a 770 B paragraph and shares a clause with `plan` and `friction`; the end-of-work duty is last and conditional on an internal state ("no work left"). No stop condition tied to "before your final answer".

**Eval status:** present but weak: n=6 over two tasks, one model, `-p` only, no control with the old text, no positive control (a mandatory directive that must move B). Without the positive control, "treatment does nothing" and "treatment never bound" cannot be told apart for behaviour (delivery alone is shown by C1). Unverified for any rewrite.

**Recommended next move:** do not add a Stop hook yet. First fix the measure (B: residual filed for the undone step; A: nothing expected), run the positive control (a mandatory "before your final answer, file a residual for each undone step"), then change one thing in the text: bind the residual to the step "before your final answer" with its reader ("the next session reads it"), and drop the empty-box duty to a clause that applies only when an entry exists.

**Prediction:** B residual filings rise from 0/3 to at least 2/3 on n=10 per arm with the model pinned; A stays at 0 entries and 0 `list` calls. If the positive control also stays at 0/3, the cause is not wording: look at the hook channel or the permission path.

**Confidence:** medium (n=6 and n=1 delivery check; one model; `-p` is non-interactive, so the "propose the session end" duty could not show).

**Outcome:**

## Closed

Outcome partial (measured 2026-12-15, root ledger 2026-12-15-scratch-start-demo-measured-residual-filed-in-3-of-10): the worked demo moved residual filing from 0 of 10 (prose) to 3 of 10 (demo) against a predicted 6 of 10; a mandatory directive gave 10 of 10. Demo alone is not enough; the closing rule needs to be a step of the task.
