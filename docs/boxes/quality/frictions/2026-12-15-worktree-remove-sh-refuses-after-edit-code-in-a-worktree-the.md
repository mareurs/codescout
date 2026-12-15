---
kind: entry
status: fixed-verified
title: 'worktree-remove.sh refuses after edit_code in a worktree: the bash language server of the codescout server holds it, and the script''s remedy is to ask an occupant'
closed: 2026-12-15
created: 2026-12-15
entry_kind: friction
friction_kind: other
log:
- '2026-12-15 inbox created codescout:0156d842-1900-4c26-aa21-990727c3e47e'
- '2026-12-15 inbox -> fixed-verified codescout:0156d842-1900-4c26-aa21-990727c3e47e'
session: 0156d842-1900-4c26-aa21-990727c3e47e
severity: low
status_since: 2026-12-15
tool: run_command
---

No detail given.

## Closed

Fixed in ff7d6698a. A language server of this session's own codescout server is kind lsp, stoppable with --stop, and the refusal says so. Verified on the real process: the script printed `lsp` and the two hint lines (pid 464493, chain sh, codescout, claude). Not exercised for real: the SIGTERM and the restart by LspManager::get_or_start. The process had ended when the worktree was removed, so only the fixture suite (297 assertions) covers the stop.
