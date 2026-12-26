---
kind: entry
status: done
title: 'edit_code TS double-indent fix replayed end to end on the new build (friction closed, 2d6c70e); left: a checked_rebase-level test and the gate (9ade814a7 not gated)'
closed: 2026-12-26
created: 2026-12-26
entry_kind: residual
log:
- '2026-12-26 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-26 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-26
---

Merged into experiments as 9ade814a7 (not gated, in no release). Left: a checked_rebase-level test of the fourth shape, and an end-to-end replay of edit_code on a build that holds 9dda2a088 (then close the friction 2026-12-17-edit-code-replace-on-a-ts-class-method-double-indents-a-body, now fixing).

**Promoted from:** scratch box of session 054d2aa0-e1a8-4cc1-a84d-8027a7417525, entry 2026-12-20-edit-code-ts-double-indent-fix-9dda2a088-sits-on-fix

## Closed

Added 3 `checked_rebase`-level unit tests for the 4th TS double-indent shape in `src/tools/symbol/edit_code.rs` (55cfde740, merged 6d3500fd1, Claude Opus approved; 71 passed: 3 new `checked_rebase_tests` + 68 `util::text::tests`, covering single-line/multi-line JSDoc at column 0, dedented control, and tab-indented `indent_unit_conflict` branch). Full release gate is tracked separately on `experiments`.
