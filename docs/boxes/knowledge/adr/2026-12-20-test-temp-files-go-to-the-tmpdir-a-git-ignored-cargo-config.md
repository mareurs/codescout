---
kind: entry
status: accepted
title: Test temp files go to the TMPDIR a git-ignored .cargo/config.local.toml names; tmpfs stays the default only where that file is missing
confidence: med
created: 2026-12-20
entry_kind: decision
log:
- '2026-12-20 accepted created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
status_since: 2026-12-20
---

**Decision:** A machine whose `/tmp` and `/dev/shm` are RAM names a disk folder once, in the git-ignored `.cargo/config.local.toml` (`[env] TMPDIR = "/abs/path"`). The committed `.cargo/config.toml` includes that file when it exists (`include = [{ path = "config.local.toml", optional = true }]`). Cargo reads it; `scripts/slot-pool.sh` (`test_tmp_base`, `use_test_tmp_base`) parses it, never sources it, walking up from the checkout as cargo does, and exports `TMPDIR` when it is unset. `scripts/gate.sh` then runs with that `TMPDIR`, makes its private per-run temp dir in that folder without the tmpfs check, and points the context snapshot and the fence sweep at it. `scripts/with-slot.sh` exports it and does not move `TMPDIR` to `/dev/shm`. `coordination_root()` in test builds uses `std::env::temp_dir()`. With no such file nothing changes: the gate's private temp dir stays on `/dev/shm`.

**Scope:** `.cargo/config.toml`, `.gitignore`, `scripts/{slot-pool,gate,with-slot}.sh`, `src/tools/native_provenance_fence.rs`; cases AK of `tests/gate-slot.sh` and `test_a_machine_that_names_a_disk_tmpdir_gets_the_private_tmpdir_there` in `tests/test_python_runner.py`. Not changed: the socket fallbacks under `/tmp` (`src/socket_discovery.rs`, `src/lsp/mux/mod.rs`; a socket path holds at most 103 bytes), the production fallback in `src/librarian/mod.rs`, and `scripts/bench_native_delivery.sh` (`BENCH_TMP_BASE`, default `/dev/shm`).

**Context:** On 2026-12-21 a peer session reported, at the operator's request, that `/tmp` (16 GB tmpfs) and `/dev/shm` on this machine are RAM shared by every session, and that the OOM killer and earlyoom killed processes, a merge gate among them (exit 143). The tmpfs default came from knowledge/reference `gate-tmpdir-on-tmpfs-vs-btrfs-for-the-nextest-test-phase` (tmpfs faster in 3 of 3 pairs, 4 s to 31 s; tests peaked at 38 MB). `/dev/shm` was chosen over `/tmp` because of a stray `.git` (bug 3c5fa35d9d2754a7, bug 171ecb0b8c6ffdf8). Measured that night: codescout's share of `/tmp` was about 14 MB; the RAM pressure came mostly from compiles (one `rustc` at 6.4 GB RSS) and other repositories' workers. An Opus subagent proposed this amendment; the user chose the shape (a local env file, `/tmp` by default, this machine sets it).

**Verified:** on a probe crate, `cargo test` (1.99.1) applies `[env]` from the included file; `cargo-nextest` 0.9.154 applies `[env]` from `.cargo/config.toml` but does not follow `include`. A worktree under `.worktrees/` finds the main checkout's file (case AK3, and `test_tmp_base` from both). `git check-ignore` matches the file.

**Alternatives considered:**
- Keep tmpfs as it is: breaks the operator's rule, though codescout's tmpfs share is small.
- A key in `~/.config/codescout/gate-pool.env`: cargo cannot read it, so a plain `cargo test` needs a second file with the same path.
- A `.env.local` at the root: cargo cannot read it, linked worktrees lack it, and `.env` is the embedder's dotenv.
- `[env]` in `$CARGO_HOME/config.toml`: applies to every repository of the machine; stays the fallback for nextest.
- A RAM guard (tmpfs only above a MemAvailable floor): a second, changing mode that does not answer the rule.
- `force = true`: would override the gate's private per-run directory.

**Consequences:**
- Easier: test temp files leave RAM on such a machine; fence roots stop piling up in `/tmp` (under the gate they go with `GATE_TMP`).
- Harder: the tmpfs speed-up (4 s to 31 s a gate) is lost there; a plain `cargo nextest run` outside the scripts still uses `/tmp`, because nextest ignores `include`; a stray `.git` above the disk folder makes the gate refuse (exit 2) instead of turning about 50 tests red.
- Unchanged: the EXDEV pins of [[2026-11-23-a-lease-of-a-gate-slot-removes-the-test-pins-and-a-plain]] (the pins link into the binary's own directory); `sccache_server_fix` still guards `GATE_TMP`.

**Open points, kept on purpose:**
- The Rust test `a_test_coordination_root_lies_in_the_temp_dir` and the fence change were merged without being compiled: the gate pool was full and the user asked to merge (555aa30d6). The next gate or targeted run must show it green. Where `TMPDIR` is unset it passes on the old code too; it tests something only on a machine with the file.
- No `[build] jobs` limit was set in the local file: no value was measured.

**Revisit when:** nextest follows `include`; a `.git` appears above the disk folder; a measurement on a quiet machine shows the disk costing more than 10% of the gate; RAM kills go on with the folder in place (then the lever is parallelism).
