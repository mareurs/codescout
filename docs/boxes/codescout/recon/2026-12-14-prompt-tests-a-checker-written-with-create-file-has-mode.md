---
kind: entry
status: done
title: 'prompt-tests: a checker written with create_file has mode 0644, and the harness refuses the first arm (OP-5)'
closed: 2026-12-24
created: 2026-12-14
entry_kind: friction
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** I wrote `check_routing.py` for the A-65 scenario with `create_file`. The file has mode 0644. The first `prompt-tdd run` ended INVALID after 54 s and 0.72 USD: "checker is not executable (OP-5): chmod +x ...". The 10 generations were never scored.

**What I did:** `chmod +x` on the checker and its test scripts, committed the mode change (`prompt-engineering` `4405c1d`, mode 100644 to 100755), and ran again. The pre-registered rule was not touched, because no response had been read.

**Worth keeping:** a checker that the harness runs must be executable. Check `ls -l` on every script a scenario names before the first arm. `create_file` does not set the bit and its answer does not mention the mode (filed as a friction on `create_file`).

## Closed

Learned: the rule or the fact is written where the evidence points. A test fails on a checker without the exec bit.

Evidence: ~/work/claude/prompt-engineering/tests/prompt_tdd/test_scenario_projects.py:123
