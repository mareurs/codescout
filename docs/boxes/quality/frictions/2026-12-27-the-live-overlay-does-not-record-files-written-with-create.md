---
kind: entry
status: fixed-verified
title: The live overlay does not record files written with create_file or through run_command, so peer activity misses most of what a live session changes
closed: 2026-12-27
created: 2026-12-27
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-27 inbox created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-27 inbox -> fixing codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-27 fixing -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: 097928bc-cddd-4b86-94ea-4b1edcde9ae7
severity: med
status_since: 2026-12-27
tool: create_file
---

**Seen:** a session had 16 changed files in a shared checkout while `overlay_edit` held no row for it, so `peer_activity` could not warn another session.

**Cause (read in the code, 2026-12-27):** `record_observed_edit_for_abs_path` (`src/librarian/kg/overlay.rs`) is called only from `src/tools/edit_file/mod.rs`, `src/tools/markdown/edit_markdown.rs` and `src/tools/symbol/edit_code.rs`. `create_file` never calls it, and neither does a write made by a shell command.

**Size (one repository, the last 3 days of `usage.db`, successful calls):** `create_file` 237 calls in 81 sessions, `edit_file` 129 in 30, `edit_code` 53 in 4. So 237 of 419 calls to the edit tools (57%) leave no row. Shell writes come on top; their number is not known, because `effect_class` marks every command as a write unless the caller says otherwise. A part of the `create_file` calls writes scratch files outside a repository; that part was not split off.

**Reproduce:** in a session with an id, `create_file` a new file in a git checkout, then read `overlay_edit` in `<resident>/<repo>/overlay.db`: no row. Do the same with `edit_file`: one row.

**Wanted:** `create_file` records like the other edit tools. For the shell, a cheap way could be the changed paths of `git status` at the end of a command that the caller did not mark as a read.

## Fix merged (2026-12-27, awaiting release verification)

Merged in `466a7c8a0` (`e305f215c`, `7fa866930`, `01cb74a7c`, `d07da7199`):
- `create_file` (`src/tools/create_file.rs`) now records successful writes via `record_observed_edit_for_abs_path` (matching `edit_file`/`edit_code`/`edit_markdown`).
- `run_command` (`src/tools/run_command/observe.rs`, `src/tools/run_command/mod.rs`, `src/librarian/kg/overlay.rs`) snapshots dirty state via `git status --porcelain=v1 -z --no-renames --untracked-files=all` + `FileStat` (`len`, `mtime_ns`, and on Unix `ctime_ns` + `ino`) before and after non-read foreground commands (500 ms prod timeout, 2048-entry cap, 256-edit batch cap in one SQLite transaction, pure-Rust `lookup_git_root`, skipping unresolvable leading `cd` and `.git/` internals).
- Shared-checkout safety: compares on-disk stats (ignoring `git add`/`git commit`/peer commits and requiring `change_ns >= started_ns - 20ms` for newly appearing existing paths so `git reset --soft`/mixed/`git rm --cached` do not credit untouched files), skips paths directly recorded by a peer (`tool_name != 'run_command'`) since `started_at`, and renders shell rows as `"changed during run_command ..."`.
- Verified in worktree: `111/111` targeted lib tests, `71/71` `tests/result_caps`, clippy default and `--no-default-features` clean. Live-verified on installed release binary `c182a8295` (`rb.sh` after full green gate `15,649` Rust + `3,461` Python tests): spawned `target/release/codescout start` in an isolated `/tmp` git repo with a pre-existing dirty peer file; verified `server.git_sha == c182a8295`, `create_file` recorded `("created_by_tool.txt", "create_file", session)`, `run_command` recorded `("shell_written.txt", "run_command", session)`, while pre-existing `peer_dirty.txt` (including after `git add peer_dirty.txt`) and `effect: "read"` command were NOT recorded in `overlay_edit`. Closing `fixed-verified`.
