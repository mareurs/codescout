---
kind: entry
status: accepted
title: The mux is the single owner of a workspace's language-server index
anchors:
- src/lsp/manager.rs#reap_orphan_index_holder sha256:d2f0f62a336851f43b00c3dfa93e70244878e0ea78c2d862670c804136176a0c
- src/lsp/mux/process.rs#run sha256:cd555ad9d24649ef36784b6cebcf9db697f40c514f1c7daa3f0657e701bd62d7
- src/lsp/mux/process.rs#kill_process_group sha256:0cf660f7a3faa4468e7bb32c0bde19b7e2e7c830259934c47e647f8d748ebdb9
- src/lsp/manager.rs#LspManager/get_or_start sha256:f793cb5117e1af5500c3b92ad9c17caeb0f8584ff8f94f2e5a49b74e8c789f49
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-23 accepted confirmed codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-25 accepted confirmed codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-12-20 accepted confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
- '2026-12-24 accepted confirmed codescout:aec19e33-e2e1-4e25-8ae3-886f5f6c76cb'
source: migrated from docs/adrs/2026-06-11-mux-single-owner-invariant.md on 2026-11-23
status_since: 2026-12-24
---

**Decision:** For a multiplexed language server, the per-workspace mux stays the one boundary that owns the server, and the invariant "at most one process holds a workspace's kotlin-lsp RocksDB index, and that process is the live mux" is enforced by three mechanisms, one per failure seam: the mux runs the server in its own process group and kills that group on every exit it can catch; before a new mux is spawned, an orphaned holder of the index lock is reaped; and a failed mux start does not fall back to a direct server, except in a test runner.

**Scope:** The languages whose server config has `mux: true` (rust and kotlin, `src/lsp/servers/mod.rs:19,118`), on unix. The orphan reap applies to kotlin only, because only kotlin-lsp holds an exclusive RocksDB index under a codescout-private analyzer home. Not covered: languages with `mux: false`, which run one direct server per codescout process; a per-user daemon or a shared transport across workspaces, which this decision rejects.

**Context:** Decided 2026-06-11. N codescout processes share one language server per workspace through the mux: the socket and lock paths are keyed by language and workspace hash under the per-user runtime directory, so every process computes the same socket. The exclusive resource is not the server but the kotlin-lsp RocksDB index (an exclusive per-directory `LOCK`, observed as `rocks/v492/LOCK` on the RocksDB build). Three seams broke the invariant on 2026-06-11: S1, the mux ownership lock and the index lock never checked each other; S2, `kill_on_drop` runs only on `Drop`, so a SIGKILLed mux left its JVM running as an orphan that held the index; S3, one branch of the mux-failure handler set `config.mux = false` and spawned a competing direct server on the same index.

**What no longer holds:** The 2026-06-11 text was a proposal ("Proposed", with an implementation plan), and it planned to `setsid` the mux itself and to reap at mux startup after the mux takes its lock. As built and verified 2026-11-23: the server child gets its own process group (`process_group(0)`), not the mux; and the reap runs in the client (`get_or_start_via_mux_waiting`) after it sees the ownership lock free and before it spawns the mux.

**Alternatives considered:**
- A per-user daemon that owns all language servers, with codescout processes as thin clients. Lost: one workspace's pain does not justify a third always-on process type with its own crash and upgrade story; the mux already is a per-workspace daemon.
- Use the RocksDB `LOCK` as the ownership lock. Lost: its path carries a version segment that changes across builds, so the ownership protocol would be coupled to an internal path of another vendor. The own lock stays, and the reap finds every `LOCK` by walking the analyzer directory, not by a fixed version.
- Each instance opens RocksDB read-only or as a secondary. Lost: not verified on this build, and writes (`didChange`) need a primary.
- One server per codescout process. Lost: that is the contention the mux exists to remove.

**Consequences:** Now easier: one place reasons about index ownership; the orphan squatter and the poisoned fallback both close. Now harder: a SIGKILL of the mux cannot be caught, so the reap before the next spawn is the only net for it; telling an orphan from a live holder must read process and lock state, never probe with a second client (that recreates the contention); the refusal on the removed fallback is agent-facing text and must name the recovery (`fuser … LOCK`, retry).

**Change scenarios absorbed:** A second Claude Code window, a debug server or a parallel subagent on the same kotlin workspace joins the mux instead of starting a competitor. A mux killed by the OOM killer or `kill -9` leaves no index squatter after the next start. A transient mux startup failure gives an actionable retry error, not a silent second server.

**Revisit-when:** A two-instance test on an upgraded kotlin-lsp build shows that concurrent index access works (a RocksDB secondary or read-only mode). Then the mux can become pure connection pooling and the reap a rare safety net.

**Evidence:** As of 2026-11-23:
- S2: `src/lsp/mux/process.rs:131-148`, the server child spawned with `.process_group(0)` and `kill_on_drop(true)`, its PGID kept; `:318-331`, on every `event_loop` exit `kill_process_group` runs (`:959-968`, `killpg` SIGTERM, 500 ms, SIGKILL); `:393-399`, SIGTERM and SIGINT handlers end the loop so that the group is killed.
- S1: `src/lsp/manager.rs:1301-1313`, `reap_orphan_index_holder` called before the mux spawn when the ownership lock was free; `:377-400` walks the analyzer home for `LOCK` files; `reap_holders_of_lock` (`:344-372`) SIGTERMs, waits 2 s, and SIGKILLs only the PIDs still holding the lock.
- S3: `src/lsp/manager.rs:1040-1081` in `LspManager::get_or_start`: a held kotlin index lock returns a `RecoverableError` naming `fuser`; otherwise, outside a test runner (`is_test_runner_exe`, failing closed), the start failure is returned and the direct fallback is refused; only a test runner sets `config.mux = false`.
- `src/lsp/mux/mod.rs:167,178`: `socket_path_for_workspace` and `lock_path_for_workspace` under the per-user runtime directory.

## Reaffirmed

2026-11-23: The anchored code changed only in a comment or a message that cited a moved `docs/adrs/` path; commit 595199368 repointed that citation to the adr box. The decision, and the code it rests on, are unchanged; the anchors are re-hashed.

2026-11-25: The anchored code changed only in a comment or message that cites this decision: the citation was repointed to docs/boxes/knowledge/adr/ in the box migration (a15dcd567). The decision holds.

2026-12-20: Checked at the bytes. The decision holds. `get_or_start` changed outside the three mechanisms: a language with no server config returns the typed `NoServerConfigured`, a mux language first refuses a remembered expired build of its server (`refusal_of_a_remembered_expired_build`), and `RecoverableError` is named by its new module path. `reap_orphan_index_holder`, `run` and `kill_process_group` are unchanged.

2026-12-24: Checked at the bytes. The decision holds: `get_or_start` still refuses the direct fallback outside a test runner. The refusal text moved to `direct_fallback_refusal`. For Kotlin it still names the recovery (`fuser … LOCK`, retry). For another multiplexed language it names no lock, because the exclusive resource of this decision is the kotlin-lsp RocksDB index; it sends the caller to the cause, which now prints with its whole chain.
