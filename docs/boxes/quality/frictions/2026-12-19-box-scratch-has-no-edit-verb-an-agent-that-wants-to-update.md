---
kind: entry
status: fixed-verified
title: 'box scratch has no edit verb: an agent that wants to update its plan or todo entry tries scratch edit and is refused (10 of 19 scratch verb refusals in 7 days of one repository, in 13 sessions; also now, find and get)'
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

Fixed on `experiments` in commits `92a13d531` and `d87cada1b` (clippy fix in `3edcb9ad3`): added `scratch edit <entry> [--old T --new T]... [--title T] [--text body|old|new -]` to `src/cli/boxes/scratch.rs` with unit tests. Verified on `3edcb9ad3`: `cargo test --lib` (782 passed, 0 failed), `cargo test --test cli_box -- core_promote` (4 passed, 0 failed), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Live binary (`2026-12-20 21:05`) lists `edit` in `codescout box scratch help`; pending `scripts/friction-probe.py` re-measurement for `fixed-verified`.

## Closed

Replayed 2026-12-21 on the installed release binary built 2026-12-20 22:26 (fix 92a13d531, d87cada1b): `box scratch edit <entry> --title T` changed the title in `scratch list`, and `--text body -` replaced the body (`scratch show` printed the new body). Residual: none.
