---
kind: entry
status: done
title: 'prompt-tests: record every response in the checker before you promise a spot-read of every run'
closed: 2026-12-24
created: 2026-12-14
entry_kind: lesson
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**Rule:** if a pre-registered rule says the spot-read covers every run, build the evidence file first: the checker appends `{arm, exit, reason, response}` for each run, passing or failing, to `~/.local/share/prompt-tdd-evidence/<scenario>/responses.jsonl` (see `emit()` in `scenarios/il3-pipe-condition-v3/il3_shapes.py`). `prompt-tdd run` prints only failing runs.

**Applies when:** you write a checker for a new `prompt-engineering` scenario, or you register a rule that counts a shape (OTHER-SHAPE, UNPARSEABLE) over all runs of a cell.

**Because:** [[2026-12-14-prompt-tests-the-harness-prints-only-failing-runs-and-my]]

## Closed

Learned: the rule or the fact is written where the evidence points. OP-4: log every response from inside the checker. (~/work/claude/prompt-engineering/docs/trackers/prompt-tdd-operating-guide.md:173 (OP-4))
