---
kind: entry
status: done
title: 'claude-md-tests: pilot the no-text arm of a CLAUDE.md line first, and register a control that does not fail as an allowed outcome'
closed: 2026-12-24
created: 2026-12-15
entry_kind: lesson
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**Rule:** to test one line of `CLAUDE.md`, write three arms (current, rewrite, no text) into the fixture with `setup.files`, run a plugin-free `claude -p` in trace mode (recipe: `prompt-engineering/scenarios/claude-md-wt-a72/` and `claude-md-role-a73/`), and run one pilot of the no-text arm before the rule is written. If that arm does not fail, put `NO MEASURED DIFFERENCE` in the rule with its limit (model, profile, no hooks) and run; do not change the stimulus until the control fails.

**Applies when:** an audit proposes to cut, rewrite or keep a line of `CLAUDE.md` or another always-loaded text, and you are about to build its test.

**Because:** [[2026-12-15-claude-md-tests-pilot-the-no-text-arm-before-the-pre]]

## Closed

Its rule is now this lesson, which every scout reads.

Evidence: [[2026-12-24-prompt-tests-run-one-pilot-of-the-arm-that-should-fail]]
