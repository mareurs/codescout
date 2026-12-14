---
kind: entry
status: open
title: 'prompt-tests: record every response in the checker before you promise a spot-read of every run'
created: 2026-12-14
entry_kind: lesson
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Rule:** if a pre-registered rule says the spot-read covers every run, build the evidence file first: the checker appends `{arm, exit, reason, response}` for each run, passing or failing, to `~/.local/share/prompt-tdd-evidence/<scenario>/responses.jsonl` (see `emit()` in `scenarios/il3-pipe-condition-v3/il3_shapes.py`). `prompt-tdd run` prints only failing runs.

**Applies when:** you write a checker for a new `prompt-engineering` scenario, or you register a rule that counts a shape (OTHER-SHAPE, UNPARSEABLE) over all runs of a cell.

**Because:** [[2026-12-14-prompt-tests-the-harness-prints-only-failing-runs-and-my]]
