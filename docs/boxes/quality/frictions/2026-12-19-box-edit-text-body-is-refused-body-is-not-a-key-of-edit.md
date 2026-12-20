---
kind: entry
status: fixing
title: 'box edit --text body - is refused (''body is not a key of edit''), though add takes --text body -: to replace a whole body an agent must first extract the old body to a file and pass --text old F --text new -'
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:057726c4-5f3a-4fa1-bfe0-2f9e242043a7'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
session: 057726c4-5f3a-4fa1-bfe0-2f9e242043a7
severity: low
status_since: 2026-12-20
tool: box
---

No detail given.

## Now

Fixed on `experiments` in commits `272243d93` and `d87cada1b`: `box edit --text body SOURCE` (and JSON `{"body": "..."}`) replaces the entry's full body while keeping frontmatter and key; lone `--text -` stays refused on `edit` per ADR `2026-11-23-a-box-verb-does-what-the-agent-meant`. Pending targeted Rust test run, clippy, and rebuild verification.
