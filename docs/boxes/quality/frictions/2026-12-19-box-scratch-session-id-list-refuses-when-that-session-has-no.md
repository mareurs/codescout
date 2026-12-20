---
kind: entry
status: fixed-verified
title: box scratch --session <id> list refuses when that session has no scratch box, so a reader that asks whether a stopped session left entries gets exit 2, not an empty list (70 refusals in 7 days of one repository; 42 from the subagents of one coordinator that followed one brief line)
closed: 2026-12-20
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:057726c4-5f3a-4fa1-bfe0-2f9e242043a7'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
- '2026-12-20 fixing -> fixed-verified codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 057726c4-5f3a-4fa1-bfe0-2f9e242043a7
severity: low
status_since: 2026-12-20
tool: box
---

No detail given.

## Now

Fixed on `experiments` in commit `64a7c2273` (test helper fix in `fc0434366`): `scratch --session <id> list` now returns exit 0 with an empty list and names the session and checked boxes directory (text and `--json`). Non-list verbs keep refusing with exit 2. Verified on `3edcb9ad3`: `cargo test --lib` (782 passed, 0 failed), `cargo test --test cli_box -- core_promote` (4 passed, 0 failed), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Smoke-tested live on text and `--json` (exit 0); pending `scripts/friction-probe.py` re-measurement for `fixed-verified`.

## Closed

Replayed 2026-12-21 on the installed release binary built 2026-12-20 22:26 (fix 64a7c2273, an ancestor of HEAD): `codescout box scratch --session <unknown id> list` exits 0 and prints `no scratch box for session <id> (checked <dir>)`, naming the scope it examined. Residual: none.
