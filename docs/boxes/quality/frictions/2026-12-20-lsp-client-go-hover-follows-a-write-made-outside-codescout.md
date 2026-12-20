---
kind: entry
status: fixed-verified
title: 'lsp::client go_hover_follows_a_write_made_outside_codescout fails without a go toolchain: the guard checks gopls only'
closed: 2026-12-20
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-20 inbox -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: b979af4a-f3a8-4f06-8bc8-df209a3f70e3
severity: low
status_since: 2026-12-20
tool: run_command
---

No detail given.

## Closed

Fixed by a peer in 7c3be5ba9 (fix(lsp): the gopls hover test skips when the go command is missing): `hover_follows_a_write_made_outside_codescout_for` now also skips when `go` is not on PATH. Verified 2026-12-20 on this laptop (gopls installed, go absent): `cargo test --lib --no-default-features go_hover_follows -- --nocapture` printed "Skipping: go not installed (gopls needs it)" and passed.
