---
kind: entry
status: open
title: 'prompt-tests: make every checker a scenario names executable before the first arm'
created: 2026-12-14
entry_kind: lesson
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Rule:** before the first `prompt-tdd run`, run `ls -l` on each script the scenario names (the checker) and `chmod +x` it. Commit the mode (100755) with the instrument.

**Applies when:** you add a scenario under `prompt-engineering/scenarios/` whose `assertions.custom` names a script, especially one written with `create_file`.

**Because:** [[2026-12-14-prompt-tests-a-checker-written-with-create-file-has-mode]]
