---
kind: entry
status: inbox
title: 'codescout writes a PANIC to .codescout/crash.log at process shutdown: ''A Tokio 1.x context was found, but it is being shutdown'' (tokio-1.50.0 runtime/time/entry.rs:602); 18 such lines in one repository''s crash.log, 2 more in a fresh linked worktree within a day'
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:1dc3d811-3b6f-4779-b62b-4ddec5f32030'
session: 1dc3d811-3b6f-4779-b62b-4ddec5f32030
severity: low
status_since: 2026-12-20
tool: codescout
---

## Evidence (auto)

- row 425373 · call:box overseer/design/list · - · 2026-12-20 06:10:51.847 · exit code 2: no collection "overseer/design" has a readme under docs/boxes/<box>/; pass the address or the name of an existing collection, as `codescout box` lists them
