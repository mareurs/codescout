---
kind: entry
status: open
title: 'workspace.toml [resources] is not applied: max_lsp_clients and idle_timeout_secs are shown but the language-server pool ignores them'
created: 2026-12-29
entry_kind: bug
log:
- '2026-12-29 open created codescout:11524cc6-514a-433f-9da3-1e332885a596'
severity: low
status_since: 2026-12-29
---

**Seen 2026-12-29** by reading the code at HEAD 68eb258c4; not run.

`workspace.toml` has a `[resources]` table with `max_lsp_clients` (default 5) and `idle_timeout_secs` (default 600). Onboarding writes both into the file, and the project status prints them (`src/tools/config/mod.rs:887`). Nothing applies them: `LspManager::new` sets `max_clients: 10` and `idle_ttl` to 30 minutes (`src/lsp/manager.rs`), and no code passes the config to it.

**Effect:** a user who lowers the limit to save memory gets no change and no message, and the status shows a limit of 5 while the real one is 10.

**Fix, one of two:** give the two values to `LspManager` (then the default must be 10 and 1800, or every workspace with the written defaults changes behaviour), or remove the table from the config, the onboarding text and the status.
