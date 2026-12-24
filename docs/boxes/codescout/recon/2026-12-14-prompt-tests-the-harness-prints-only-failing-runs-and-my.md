---
kind: entry
status: done
title: 'prompt-tests: the harness prints only failing runs and my checkers recorded nothing, so no passing plan could be spot-read'
closed: 2026-12-24
created: 2026-12-14
entry_kind: friction
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** A-65, A-66 and A-67 each pre-registered "the spot-read runs on every cell". `prompt-tdd run` prints a reason only for a failing run. The checkers `check_routing.py` and `check_read_plan.py` print a reason and record nothing. So the plans of the passing runs (8 in A-65, 8 in A-66, 37 in A-67) were never read, and OTHER-SHAPE could be counted only on failing runs. The il3 scenarios did not have this gap: `il3_shapes.emit()` appends each response, passing or failing, to `~/.local/share/prompt-tdd-evidence/<scenario>/responses.jsonl` when `PROMPT_TDD_SCENARIO_DIR` is set.

**What I did:** wrote the limit into each Closed section ("passing runs print nothing, so their plans were not read") and did not change the checker after the rule was registered.

**Worth keeping:** a rule that promises a spot-read of every run needs a checker that records every response. Copy the `emit()` pattern of `il3_shapes.py` into the checker before the first arm, and mutation-test it like the scoring.

## Closed

Learned: the rule or the fact is written where the evidence points. Same rule as [[2026-12-14-prompt-tests-record-every-response-in-the-checker-before-you]]. (~/work/claude/prompt-engineering/docs/trackers/prompt-tdd-operating-guide.md:173 (OP-4))
