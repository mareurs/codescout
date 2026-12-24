---
kind: entry
status: done
title: 'prompt-tests: make every checker a scenario names executable before the first arm'
closed: 2026-12-24
created: 2026-12-14
entry_kind: lesson
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**Rule:** before the first `prompt-tdd run`, run `ls -l` on each script the scenario names (the checker) and `chmod +x` it. Commit the mode (100755) with the instrument.

**Applies when:** you add a scenario under `prompt-engineering/scenarios/` whose `assertions.custom` names a script, especially one written with `create_file`.

**Because:** [[2026-12-14-prompt-tests-a-checker-written-with-create-file-has-mode]]

## Closed

Learned: the rule or the fact is written where the evidence points. Test guard and error text hold the rule.

Evidence: ~/work/claude/prompt-engineering/tests/prompt_tdd/test_scenario_projects.py:123; ~/work/claude/prompt-engineering/scripts/score_arm.py:106
