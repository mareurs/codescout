---
kind: entry
status: inbox
title: worktree-remove.sh --wait 400 returns at once while the session's own rust-analyzer mux holds the worktree; the mux idles out only after the session flushes its LSP clients
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
session: 53442150-b8fe-42da-8e11-5db8672645c2
severity: low
status_since: 2026-12-18
tool: worktree-remove.sh
---

Not reproduced 2026-12-18 (installed binary, scripts/worktree-remove.sh as of 9a08e34bc): a throwaway cargo worktree where edit_code had started rust-analyzer (usage.db lsp_events 19910) answered `no holders under <path>` with --wait 20, so the mux did not hold the path in that case. The filing session left no holder rows. To reopen: file the `PID KIND CMDLINE` rows the script printed and the elapsed time of --wait 400, from a worktree of this repository that the session itself had edited with edit_code.
