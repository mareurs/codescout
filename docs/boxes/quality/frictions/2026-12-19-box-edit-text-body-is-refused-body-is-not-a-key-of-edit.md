---
kind: entry
status: fixed-verified
title: 'box edit --text body - is refused (''body is not a key of edit''), though add takes --text body -: to replace a whole body an agent must first extract the old body to a file and pass --text old F --text new -'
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

Fixed on `experiments` in commits `272243d93` and `d87cada1b` (test fixture fixed in `fc0434366`): `box edit --text body SOURCE` (and JSON `{"body": "..."}`) replaces the entry's full body while keeping frontmatter and key; lone `--text -` stays refused on `edit` per ADR `2026-11-23-a-box-verb-does-what-the-agent-meant`. Verified on `3edcb9ad3`: `cargo test --lib` (782 passed, 0 failed), `cargo test --test cli_box -- core_promote` (4 passed, 0 failed), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Release binary rebuilt at 2026-12-20 21:05; pending `scripts/friction-probe.py` re-measurement for `fixed-verified`.

## Closed

Replayed 2026-12-21 on the installed release binary built 2026-12-20 22:26 (fix 272243d93): `box quality/bugs edit <key> --text body -` exits 0, commits the entry, and the file ends with the new body. Residual: none.
