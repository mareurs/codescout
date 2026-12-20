---
kind: entry
status: fixing
title: 'box promote: the promoted entry gets a shortened title with ''(from <box>/<collection>)'' and a key with a ''-from-<box>-<collection>'' suffix, because the source key exists in the source collection; it needs an extra ''edit --title'' and the key stays odd'
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:6f8626b7-5c3e-4981-9fcd-4638299fcc7f'
- '2026-12-20 inbox -> fixing fix/triage-wave-a-b (cea64efe2, 3bb9cc3de)'
session: 6f8626b7-5c3e-4981-9fcd-4638299fcc7f
severity: low
status_since: 2026-12-20
tool: box
---

No detail given.

## Now

Fixed on branch `fix/triage-wave-a-b` in commits `cea64efe2` and `3bb9cc3de`: `promote` preserves the full source title and retries with a clean `-2` (`-3`, ...) `extra.fixed_stem` suffix on same-day key collision. ADR `2026-11-23-a-box-verb-does-what-the-agent-meant` amended. Pending Rust test run (disk slots currently full) and merge/rebuild verification.
