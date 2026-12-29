---
kind: entry
status: done
title: 'Question for the operator: turn off cargo check on save in rust-analyzer on the desktop, to spare the SSD'
closed: 2026-12-29
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
- '2026-12-29 open -> done codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
status_since: 2026-12-29
---

**Decide:** put `checkOnSave = false` in `~/.config/rust-analyzer/rust-analyzer.toml` of the desktop.

- **Yes (recommended):** rust-analyzer stops its `cargo check` of the whole workspace, which writes a `target/` of 1 to 2.2 GiB in each worktree on the SSD (seen in six worktrees on 2026-12-29) and wrote 1.3 GB in 100 s in the main checkout. codescout does not read those results (`docs/conventions/gate-ram-tier.md`). The cost: an editor that uses rust-analyzer on this machine shows no cargo errors on save.
- **No:** the writes stay.

**Their yes starts:** write the file, then check that a new language server makes no `target/flycheck0`.

**What stops it:** only the operator knows whether they use an editor with rust-analyzer on this machine.

## Closed

Answered yes on 2026-12-29 (through the operator's delegate). `checkOnSave = false` is in `~/.config/rust-analyzer/rust-analyzer.toml` of the desktop. Checked with rust-analyzer 1.99.1 on a small crate, with an open and a save: `target/flycheck0` appears without the setting and not with it. The server still writes `target/debug` (build scripts and proc macros). Servers that ran before keep the old behaviour until they start again.
