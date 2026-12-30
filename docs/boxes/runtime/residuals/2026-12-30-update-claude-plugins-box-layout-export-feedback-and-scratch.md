---
kind: entry
status: done
title: Update claude-plugins box-layout, export-feedback, and scratch-pointer tests when shipping bare-box-no-writes
claimed_by: d0e4be1c
closed: 2026-12-30
created: 2026-12-30
direction: box
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: bare-box-no-writes
status_since: 2026-12-30
---

When releasing the `codescout` binary containing `e2e6eb771` (`bare-box-no-writes`), update `claude-plugins` in lockstep:
- `codescout-companion/skills/box-layout/layout-fixture.test.sh:172-190`: asserts a bare `codescout box` leaves ` M .gitignore|?? .codescout/|?? docs/|` and then `check --json` is shown (both fail once bare `box` writes nothing).
- `codescout-companion/skills/box-layout/SKILL.md:30` and `references/execute.md:20`: state that a bare `codescout box` "writes into the tree" (`box-layout.test.sh:102` pins that sentence).
- `codescout-companion/skills/export-feedback/export_feedback.py:244-250` and `export-feedback.test.sh:95-97,181-186`: handle a `skeleton` key on `box --json` (which never creates a skeleton).
- `tests/acceptance/scratch-pointer/loop.py:106-110` (help text) and `:526` (`view = box()` assumed to create the root ledger).

## Closed

Synced and merged into claude-plugins main (7b17212cf, branch bare-box-claude-plugins-sync, commits d92c68f2, 6762da56, c0f4296f): verified against installed fc5a08301 binary (box-layout 301/0, layout-fixture 64/0 post-merge, export-feedback 91/0, tests/run-all.sh rc 0, loop.py selftest green).
