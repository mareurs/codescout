---
kind: entry
status: open
title: The umbrella workspace.toml of the desktop names five project roots that do not exist, so codescout index warns on each run
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
status_since: 2026-12-28
---

**What:** on the desktop, `codescout index --status` and `--verify` in this repository print one `workspace.toml [[project]] entry is not a member` warning per bad entry (`merge_declared_projects`, `src/workspace.rs`), and the warning does not name the file. The entries are in the umbrella file `/home/marius/work/claude/.codescout/workspace.toml` (dated 2026-06-09), not in this repository's own git-ignored `.codescout/workspace.toml`, which lists only `codescout`.

**Entries whose directory is missing (checked 2026-12-28):** code-explorer.old, jetbrains-debugger-mcp-plugin, jetbrains-index-mcp-plugin, serena, kotlin-vscode (`kotlin-lsp/kotlin-vscode`). A sixth warning is for id `root` with root `.`, which is refused as not below the workspace root.

**Fix, not done:** remove the five entries from the umbrella file; it is outside this repository, so the operator decides. Separately, the warning could name the path of the file it read: the first reading of it blamed the wrong file.

**Done when:** `codescout index --status` prints no such warning on the desktop.
