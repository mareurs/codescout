---
kind: entry
status: open
title: 'scratch start text: a closing directive in the hook text filed residual in 10 of 10 sessions, as against 3 of 10 for the advice form'
created: 2026-12-15
entry_kind: note
log:
- '2026-12-15 open created codescout:c01701c7-14f5-4008-a7b8-d572b5c7479f'
status_since: 2026-12-15
topics:
- scratch
- prompt
- measurement
---

Follow-up of 2026-12-15-scratch-start-demo-measured-residual-filed-in-3-of-10 (same day, same setup: `claude -p`, sonnet, task B with one undone step, fresh sandbox and resident root per run, the merged binary first on PATH, plugin via --plugin-dir, n=10, 1.95 USD).

Arm `imperative`: the hook text keeps the demo (plan filed, add and list with their real output) and replaces the advice sentence with the control wording: `Before your final answer, run codescout box scratch add --kind residual --title T once for each step you leave undone; the next session reads it. Then run codescout box scratch close <key> done.` 732 B with a worst-case key (limit 770). Plugin copy edited in the session scratchpad only; claude-plugins main is unchanged (it holds the advice form).

Result: residual filed in 10 of 10 runs; the plan closed in 10 of 10; the seed was injected in 10 of 10; 0 `scratch list` calls; no other `scratch add` kind; all runs rc=0. Reference arms of the same day: prose 0 of 10, demo with advice 3 of 10, control (directive in the task prompt) 10 of 10. 10 of 10 against 3 of 10 is Fisher p about 0.003 (two-sided). Prediction was at least 8 of 10: met.

Reading. The demo shows the commands; the imperative makes the final-answer step a duty. A directive in hook context reaches the same rate as one in the user prompt on this task. Advice phrasing (`file each step you leave undone`) was the weak part.

Caveats. Task B only: it has exactly one clearly failed step. Task A (nothing left undone) was not run for this arm, so the false-positive rate of the directive is unmeasured: a model told to file a residual for each undone step may file one when nothing is undone, or file noise. `-p` only, one model, experimenter-written task. Not yet applied to the plugin: claude-plugins main holds the advice form.

False-positive check (same day, 1.86 USD): the same arm on task A (add the function and tests, nothing left undone), n=10: residual filed in 0 of 10 runs; the plan closed in 10 of 10; no other `scratch add` kind; 0 `scratch list` calls; seed injected 10 of 10; all rc=0. The directive does not make the model file noise when nothing is undone.

Next (needs the operator): apply the imperative wording to scratch-pointer.mjs and its tests in claude-plugins (the tests pin the advice form), then a release of the plugin when the operator decides.
