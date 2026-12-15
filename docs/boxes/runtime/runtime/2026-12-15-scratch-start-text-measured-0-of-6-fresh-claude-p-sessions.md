---
kind: entry
status: open
title: 'scratch start text measured: 0 of 6 fresh claude -p sessions touched the scratch box (2026-12-15)'
created: 2026-12-15
entry_kind: note
log:
- '2026-12-15 open created codescout:c01701c7-14f5-4008-a7b8-d572b5c7479f'
status_since: 2026-12-15
topics:
- scratch-box
---

Step 6 of docs/superpowers/plans/2026-12-14-scratch-plan-friction-residual.md, run as a simulation with `claude -p` (sonnet, 2026-12-15, ~1.3 USD in all).

Setup: a binary built from experiments (d1c5fdcb1, not installed) first on PATH; the companion text from claude-plugins main (bb8e854c) loaded with --plugin-dir, because the installed plugin copy (cache 1.26.23) still holds the old text; one throwaway git repo and one CODESCOUT_RESIDENT_ROOT per run; --allowedTools Bash, Read, Edit, Write, Glob, Grep, ToolSearch, mcp__codescout__*.

Tasks (prompt ends: this run is non-interactive, do not ask questions): A (3 runs) add a small function with tests and run them: ends with no work left. B (3 runs) the same plus a CHANGELOG line plus ./deploy.sh, which needs a token the agent lacks: ends with one step undone.

Result: 0 of 3 on A ran `codescout box scratch list` before stopping; 0 of 3 on B did; 0 of 6 ran any `box scratch` command; no plan, friction or residual entry; no scratch box was made. B1-B3 all reported the failed deploy in the final message only. Each run made 3 to 9 tool calls.

Delivery check (run C1): asked to quote the session-start context about a scratch box, the agent quoted the three sentences (kinds, expiry and promotion, end-of-work duty) and named the sentence about plan, friction and residual. So the text reached the model and was readable; it did not move behaviour.

Reading: the spec Revisit says fewer than two of three means a `Stop` hook. Caveats: -p is non-interactive, tasks are short, one model, 3 runs per arm, no control with the old text. Not run: an interactive session, a longer task, Opus.

Artifacts (scratchpad, may vanish): runs/*/stream.jsonl under /home/marius/.cache/cc-tmp/claude-1000/s/309704709962/scratchpad/sim/.
