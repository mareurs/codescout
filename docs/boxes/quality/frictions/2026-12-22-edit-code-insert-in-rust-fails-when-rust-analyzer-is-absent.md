---
kind: entry
status: inbox
title: edit_code insert in Rust fails when rust-analyzer is absent, and its hint talks about a Kotlin LSP lock
created: 2026-12-22
entry_kind: friction
friction_kind: other
log:
- '2026-12-22 inbox created codescout:573f11e1-9f1a-4d45-b171-51872b6604e4'
session: 573f11e1-9f1a-4d45-b171-51872b6604e4
severity: low
status_since: 2026-12-22
tool: edit_code
---

## Evidence (auto)

- row 504695 · edit_code · mux_startup_fail · 2026-12-22 07:57:39.148 · mux startup failed for rust: mux process failed to start: Error: failed to spawn LSP server: rust-analyzer Caused by: No such file or directory (os error 2) — hint: The language server `rust-analyzer`
