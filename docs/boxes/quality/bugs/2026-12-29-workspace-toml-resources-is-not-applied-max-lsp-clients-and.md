---
kind: entry
status: fixed
title: 'workspace.toml [resources] is not applied: max_lsp_clients and idle_timeout_secs are shown but the language-server pool ignores them'
closed: 2026-12-29
created: 2026-12-29
entry_kind: bug
log:
- '2026-12-29 open created codescout:11524cc6-514a-433f-9da3-1e332885a596'
- '2026-12-29 open -> fixed codescout:11524cc6-514a-433f-9da3-1e332885a596'
severity: low
status_since: 2026-12-29
---

**Seen 2026-12-29** by reading the code at HEAD 68eb258c4; not run.

`workspace.toml` has a `[resources]` table with `max_lsp_clients` (default 5) and `idle_timeout_secs` (default 600). Onboarding writes both into the file, and the project status prints them (`src/tools/config/mod.rs:887`). Nothing applies them: `LspManager::new` sets `max_clients: 10` and `idle_ttl` to 30 minutes (`src/lsp/manager.rs`), and no code passes the config to it.

**Effect:** a user who lowers the limit to save memory gets no change and no message, and the status shows a limit of 5 while the real one is 10.

**Fix, one of two:** give the two values to `LspManager` (then the default must be 10 and 1800, or every workspace with the written defaults changes behaviour), or remove the table from the config, the onboarding text and the status.

## Closed

Fixed in 6146587d9, merged into `experiments` in 58ad48d71 (local, not in an installed binary). The second way was taken: the `[resources]` table is gone from the config, the onboarding output and the project status. The pool keeps its own values (10 clients, 30 minutes). An old file that still has the table loads, also when a value in it has the wrong type; the table is ignored.

Checked: three tests failed before the change and pass after it; 1,543 tests of the touched areas pass; clippy is clean for the default set and for `--no-default-features`. After taking `experiments` into the branch, 103 targeted tests and clippy (default set) pass. The full gate was not run.
