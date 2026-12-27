---
kind: entry
status: fixed
title: LSP mux uses tokio::signal::unix for SIGTERM/SIGINT, which hangs under codex sandbox seccomp blocking sendto(2)
anchors:
- src/lsp/mux/process.rs sha256:31dabb6b34e02f4ec04740e6016de1ff8e7d560202be982d6efc8f2b81e2be4e
closed: 2026-12-27
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-27 open -> landed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-27 landed -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-27
---

**Summary:** `src/lsp/mux/process.rs` (`event_loop`) still installs `SIGTERM` and `SIGINT` handlers via `tokio::signal::unix::signal(...)`. Tokio's Unix signal driver wakes via `UnixStream::pair` (`sendto(2)`), which `codex sandbox` seccomp denies with `EPERM`, so an LSP mux spawned inside that sandbox ignores `SIGTERM` and `SIGINT` (the same root cause fixed for `codescout start` in `9469af5f4` / [[2026-12-25-codescout-start-does-not-exit-on-sigterm-in-a-codex-sandbox]]).

**Impact:** Low — the mux's idle timeout bounds its lifetime, so it does not stay alive forever, unlike `codescout start`.

**Origin:** Spotted during adversarial review of `fix/start-sigterm` (`8a5344d06`, IMPORTANT-3).

**Fix:** Reuse the POSIX `pipe`/`pipe2` self-pipe signal handler (`ShutdownSignals` / `unix_signals` from `src/server.rs`, moved to a shared Unix signal helper) in `src/lsp/mux/process.rs`.

## Now

Fixed in `d67abf59f` and `eda86b406` (merged into `experiments` at `f65d53246`).

- Extracted the POSIX `pipe2`/`pipe` self-pipe signal handler (`ShutdownSignals` and `create_nonblocking_pipe`) into `src/util/signals.rs`, parameterized by `watched_mask`: `install()` watches `SIGTERM`/`SIGHUP`/`SIGINT` for `src/server.rs`, while `install_term_and_int()` watches only `SIGTERM`/`SIGINT` (preserving existing `SIGHUP` disposition) for `src/lsp/mux/process.rs`.
- Installed `ShutdownSignals::install_term_and_int()` in `mux::process::run()` before spawning the LSP child, raced the `initialize` handshake against `signals.recv()`, and routed all post-spawn exits through the shared `child.kill()` + `kill_process_group(pgid)` + bound-socket removal + `reclaim_kotlin_analyzer_home()` teardown.
- Verified: `tests/server_exit_record.rs` (`11/11`, including Linux seccomp-bpf `SYS_sendto -> EPERM` tests for both ready mux `SIGTERM`/`SIGINT` and pre-`ready` handshake `SIGTERM` reaping LSP grandchildren), `tests/safety_comments.rs` (`3/3`), `lsp::mux::process` + `util::signals` (`30/30`), `cargo clippy --lib --bins --test server_exit_record --test safety_comments` and `--no-default-features --lib --bins` (0 warnings), `rustfmt --check` clean.

## Fix provenance

- **SHA:** `d67abf59f2134d64795768c6280b0ae8c26f411f` (`experiments`)
- **patch-id:** `f2d19662ecefa53217a72aedd3e47f0912c235c1`
- **SHA:** `eda86b40648053425868fab873e67e1141612be5` (`experiments`)
- **patch-id:** `1a3b891f1ff5b95af924ca4c8add20ede9546206`
