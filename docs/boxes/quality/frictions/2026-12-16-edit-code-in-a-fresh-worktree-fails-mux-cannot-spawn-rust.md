---
kind: entry
status: fixed-verified
title: 'edit_code in a fresh worktree fails: mux cannot spawn rust-analyzer (ENOENT), and the hint talks about locks and orphaned LSPs'
closed: 2026-12-18
created: 2026-12-16
entry_kind: friction
friction_kind: other
log:
- '2026-12-16 inbox created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 28c74d07-82b2-4a16-82e4-2beddb82a7ad
severity: med
status_since: 2026-12-18
tool: edit_code
---

`edit_code` with `workspace` set to a new linked worktree answered `mux startup failed for rust ... failed to spawn LSP server: rust-analyzer ... No such file or directory`.

On this machine `rust-analyzer` is not on PATH: there is no `~/.cargo/bin/rust-analyzer`; `rustup which rust-analyzer` finds it under the toolchain folder.
The hint names another mux, the lock-file directory and orphaned LSPs. None of these is the cause, and it names no way to make the edit.
Workaround: text edit with `edit_file`.

Same day, same cause: `./scripts/gate.sh` went red with 8 tests (lean and default lanes) that start a real Rust language server (`tools::symbol::tests::symbols_path_type_*` and others): `Failed to start LSP server: rust-analyzer: No such file or directory`. Cargo here is `/usr/bin/cargo`; rust-analyzer exists only in the rustup toolchain folder. A symlink to it at the front of PATH is the workaround.

**Fixed 2026-12-17:** branch `fix/friction-wave-1`, commit 1dd91958d, merged into experiments at f4838ecca. A mux child that cannot find the server binary now gets a hint that names the binary and PATH. Test: `lsp::manager::tests::a_missing_server_binary_report_names_the_binary_and_not_the_lock`. Not yet re-measured with scripts/friction-probe.py.

**Cause removed on this machine, 2026-12-16:** `~/.cargo/bin/rust-analyzer -> /usr/bin/rustup`. Still open: the error hint names locks and orphaned LSPs when the binary is missing.


## Evidence (auto)

- row 621477 · edit_code · mux_startup_fail · 2026-12-16 17:40:51.304 · mux startup failed for rust: mux process failed to start: Error: failed to spawn LSP server: rust-analyzer Caused by: No such file or directory (os error 2) — hint: Check that another codescout mux is

## Closed

Replayed 2026-12-18 on the installed binary and the running server: a fresh linked worktree of a throwaway cargo project, edit_code replace of `hello` with `workspace` pinned to the worktree. Answer: status ok, checked syntax and symbols. The file changed in the worktree only (the main checkout kept its old body). usage.db lsp_events row 19910: language rust, reason new_session, outcome success, at the time of the call. Limit: the project is tiny and the language server may have started from a shared mux, so this does not prove a large project.
