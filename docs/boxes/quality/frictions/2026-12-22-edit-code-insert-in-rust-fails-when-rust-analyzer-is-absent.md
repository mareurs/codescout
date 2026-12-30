---
kind: entry
status: fixed-verified
title: edit_code insert in Rust fails when rust-analyzer is absent, and its hint talks about a Kotlin LSP lock
closed: 2026-12-25
created: 2026-12-22
entry_kind: friction
friction_kind: other
log:
- '2026-12-22 inbox created codescout:573f11e1-9f1a-4d45-b171-51872b6604e4'
- '2026-12-24 inbox -> fixing codescout:aec19e33-e2e1-4e25-8ae3-886f5f6c76cb'
- '2026-12-25 fixing -> fixed-verified codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
session: 573f11e1-9f1a-4d45-b171-51872b6604e4
severity: low
status_since: 2026-12-25
tool: edit_code
---

**What happens:** `edit_code` on a Rust file fails with `mux startup failed for rust: ... No such file or directory`. The answer carries two hints: the right one ("`rust-analyzer` was not found on PATH") and then one about an orphaned Kotlin LSP (`fuser <kotlin-lsp-home>/.../rocks/*/LOCK`), which does not apply.

**Measured 2026-12-24 (`.codescout/usage.db`, `tool_calls`, `err_family='mux_startup_fail'`, `edit_code` on `.rs` paths, 2026-12-20 to 2026-12-23):** 7 failures in 3 sessions, beside 9 successes in 4 other sessions.

**Cause on this machine (checked 2026-12-24):** `rust-analyzer` is installed (a rustup component), and its only launcher is `/usr/lib/rustup/bin/rust-analyzer`, which `/etc/profile.d/rustup.sh` puts on PATH for a login shell. Of 12 running `codescout start` processes, 10 had a PATH without that folder. `~/.cargo/bin` holds no `rust-analyzer` shim.

**Two separate things to fix:** (1) the machine: a launcher in a folder that every session has on PATH; (2) codescout: the Kotlin hint must appear only for a Kotlin server.

## Evidence (auto)

- row 504695 · edit_code · mux_startup_fail · 2026-12-22 07:57:39.148 · mux startup failed for rust: mux process failed to start: Error: failed to spawn LSP server: rust-analyzer Caused by: No such file or directory (os error 2)

## Now

**The machine half, fixed 2026-12-24:** `~/.cargo/bin/rust-analyzer` is a symlink to `/usr/bin/rustup`, in a folder that every running server had on PATH. Checked with an `edit_code` rename in a throwaway crate, from a server started before the link.

**Seen again 2026-12-30 on a second machine:** the link is machine state, so a move to another machine loses it: 38 of 46 running servers had no `rust-analyzer` on PATH and `references` on a Rust file failed. Same repair: `ln -s /usr/bin/rustup ~/.cargo/bin/rust-analyzer`; the running servers find it with no restart.

**The code half, fixed 2026-12-24:** `b37058167` (patch-id `416c553a8fcb9e0e8c27a87a92efac71c4ae149c`), on local `experiments`, not in the installed binary yet. Only Kotlin gets the lock advice, and the error prints its whole cause. Test: `the_direct_fallback_refusal_shows_the_cause_and_the_kotlin_lock_for_kotlin_only`; it fails when the cause chain is cut.

**Close when:** after the next `./scripts/rb.sh`, a server with no `rust-analyzer` on PATH answers with the "not found on PATH" hint and no Kotlin text.

## Closed

Replayed 2026-12-25 on the installed build d1ecb398c (holds b37058167): `codescout start` over stdio with `PATH=/usr/bin:/bin` on a throwaway crate, then `edit_code` insert in `src/lib.rs`. The answer names the cause (`failed to spawn LSP server: rust-analyzer ... No such file or directory`) and the hint `The language server rust-analyzer was not found on PATH`. It holds no Kotlin text. In `usage.db`, no `mux_startup_fail` row since 2026-12-24.
