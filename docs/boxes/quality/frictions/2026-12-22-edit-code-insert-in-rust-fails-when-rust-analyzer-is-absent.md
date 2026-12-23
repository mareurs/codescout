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

**What happens:** `edit_code` on a Rust file fails with `mux startup failed for rust: ... No such file or directory`. The answer carries two hints: the right one ("`rust-analyzer` was not found on PATH") and then one about an orphaned Kotlin LSP (`fuser <kotlin-lsp-home>/.../rocks/*/LOCK`), which does not apply.

**Measured 2026-12-24 (`.codescout/usage.db`, `tool_calls`, `err_family='mux_startup_fail'`, `edit_code` on `.rs` paths, 2026-12-20 to 2026-12-23):** 7 failures in 3 sessions, beside 9 successes in 4 other sessions.

**Cause on this machine (checked 2026-12-24):** `rust-analyzer` is installed (a rustup component), and its only launcher is `/usr/lib/rustup/bin/rust-analyzer`, which `/etc/profile.d/rustup.sh` puts on PATH for a login shell. Of 12 running `codescout start` processes, 10 had a PATH without that folder. `~/.cargo/bin` holds no `rust-analyzer` shim.

**Two separate things to fix:** (1) the machine: a launcher in a folder that every session has on PATH; (2) codescout: the Kotlin hint must appear only for a Kotlin server.

## Evidence (auto)

- row 504695 · edit_code · mux_startup_fail · 2026-12-22 07:57:39.148 · mux startup failed for rust: mux process failed to start: Error: failed to spawn LSP server: rust-analyzer Caused by: No such file or directory (os error 2)

## Now

The machine half is fixed 2026-12-24: `~/.cargo/bin/rust-analyzer` is a symlink to `/usr/bin/rustup`, a folder that every running server had on PATH. Checked from a server started before the link and without `/usr/lib/rustup/bin` on PATH: `edit_code` rename in a two-function throwaway crate changed both places. The first two tries, seconds after the language server started and under high machine load, were refused ("No references found at position", then "LSP cancelled non-idempotent request") and wrote nothing.

Left: the code half. A failed start of a Rust server must not print the hint about an orphaned Kotlin LSP.
