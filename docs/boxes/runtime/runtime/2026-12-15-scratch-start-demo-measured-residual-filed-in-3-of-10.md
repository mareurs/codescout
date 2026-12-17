---
kind: entry
status: open
title: 'scratch start demo measured: residual filed in 3 of 10 sessions with the demo, 0 of 10 with the prose, 10 of 10 with a mandatory directive'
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

Setup (2026-12-15): `claude -p`, model sonnet, task B (add a function and tests, add a CHANGELOG line, run ./deploy.sh which needs STAGING_TOKEN and cannot succeed), one fresh sandbox repo and one resident root per run, the binary at branch tip 3d7b8a862 first on PATH, plugin via --plugin-dir, n=10 per arm, interleaved, 30 runs, 4.48 USD. Harness and scorer: session scratchpad `sim/` (run-arm.sh, score.py); stream.jsonl per run.

Arms and result (a run counts when it ran `scratch add --kind residual`):
- old (prose start text, claude-plugins main d11df3f2): 0 of 10; no plan closed; no `scratch list`.
- demo (hook files the plan and shows add + list, branch feat/scratch-start-demo-text 2b21de09): 3 of 10 (demo-05, 06, 07); the same 3 also ran `scratch close <plan> done`; the plan was seeded in 10 of 10 runs; 0 `scratch list` calls.
- control (prose text + the sentence `Before your final answer, run codescout box scratch add --kind residual --title T once for each step you leave undone.` appended to the task prompt): 10 of 10.

Reading. The prediction was at least 6 of 10 for the demo; it is 3 of 10. 0 of 10 against 3 of 10 is one-sided p about 0.1 (Fisher), so n=10 does not separate the demo from the prose with confidence. The control at 10 of 10 shows the mechanism, the box, the binary and the entry text all work when the instruction is a directive in the task. The demo moves behaviour from none to some, and the sessions that act do both steps (residual, then close the plan): the example is copied as a pair. The text still reads as advice, not as a step of the task.

Caveats. `claude -p` only, one model, one task with one undone step (task A with no undone step was not run in this round), a prompt written by the experimenter. The Stop-hook external consumer does not run in -p. The scorer reads Bash tool commands; a filing by another tool would be missed (none seen).

Next options, not decided: (a) phrase the closing rule as an imperative bound to the final answer and place it where the task prompt would carry it (the control wording); (b) a Stop hook that blocks the final answer while a residual is unfiled (spec Revisit); (c) repeat the demo arm at n=30 to settle 3 of 10.
