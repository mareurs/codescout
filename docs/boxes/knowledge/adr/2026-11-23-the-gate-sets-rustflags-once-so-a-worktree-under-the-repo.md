---
kind: entry
status: adopted
title: The gate sets RUSTFLAGS once, so a worktree under the repo and the main checkout build the same artifact hashes
closed: 2026-11-23
confidence: medium
created: 2026-11-23
entry_kind: proposal
log:
- '2026-11-23 proposed created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
- '2026-11-23 proposed -> adopted codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
source: experiments E14, E14b, E14c, E14d, 2026-11-23, ripper; E7 fingerprints
status_since: 2026-11-23
---

**Decision:** `lease_gate_target` in `scripts/slot-pool.sh` exports `RUSTFLAGS` with the one flag set that `.cargo/config.toml` gives the host target (`-C link-arg=-fuse-ld=mold`), unless the caller has set `RUSTFLAGS` or `CARGO_ENCODED_RUSTFLAGS`. Then a gate run in a worktree under `<repo>/.worktrees/` and a gate run in the main checkout build the same artifact hashes.

**Rests on:** [[2026-11-23-the-gate-may-run-at-one-constant-path-in-nested-namespaces]]

**Scope:** the gate and `scripts/with-slot.sh` runs that lease a slot. It does not cover a plain `cargo` in a shell, a CI job, or a build with `--target`.

**Context (2026-11-23):** two E7 runs of the same six build commands shared 0 of 1247 artifact hashes, registry crates included. The fingerprints of `serde` in the two slots differed only in `deps`, `local` and `rustflags`: the flag was there twice in one and once in the other. Cargo joins the `rustflags` arrays of every `.cargo/config.toml` on the way up from the working directory. A worktree at `<repo>/.worktrees/x` sees its own copy and the main checkout's copy. The constant path of `scripts/in-canon-ns.sh` has no config above it, so the wrapper hides the problem. A plain lessee does not. The recipe is the box `debug` entry "A worktree under the main checkout doubles the rustflags and changes every artifact hash".

**Experiments:** `cargo check -p serde -v`, one variable at a time, no sccache unless stated.
- E14: the target dir, a checkout outside the repo, and the wrapper, all from the main checkout: the same 4 artifact names in every variant.
- E14b: the gate's `CARGO_INCREMENTAL=0` and `CARGO_PROFILE_DEV_DEBUG=line-tables-only`, and sccache on: the same names.
- E14c: one worktree under the repo. Plain: 2 mold flags, 1 of 4 names shared with the main checkout. Through the wrapper: 1 flag, 4 of 4.
- E14d: the same worktree, plain, with `RUSTFLAGS='-C link-arg=-fuse-ld=mold'` in the environment: 1 flag, 4 of 4.
- E11, second run, with the stderr diagnostics of the shell suite: 40 runs (10 per cell, plain and wrapper, quiet and loaded up to load 170), 0 failures. The flaky `worktree_remove` case is not reproduced; the first E11 run also had 0 of 40. A 0 in an isolated run does not show that the case is not racy, because the E10 failure came in the full test lane.

**Alternatives considered:**
- Run every gate through the wrapper. Fixes the split and the incremental path together, but it was adopted as opt-in, and it needs user namespaces.
- Keep worktrees outside the repo tree. Removes the second config copy at the source, but many documents and scripts name `.worktrees/`, so it is a convention change with a wide reach.
- Remove the `rustflags` from `.cargo/config.toml` and set them in a linker wrapper. Touches the Windows and CI builds.
- Do nothing. The cost is a full rebuild at each switch between a main-checkout lessee and a worktree lessee, and a slot that keeps both sets.

**Consequences:**
- now easier: one hash set for all gate lessees, so a lessee switch rebuilds only the diff; a slot holds one set.
- now harder: `RUSTFLAGS` replaces every config `rustflags` and applies to every target, so a gate command with `--target` would get the mold flag; the tests that run `cargo` inherit it; the first gate after the change rebuilds every slot once.

**Change scenarios absorbed:** a new worktree location under the repo; a second `.cargo/config.toml` above the checkout; a developer who keeps the main checkout and a worktree on one slot.

**Decides when:** it is adopted only if both open checks pass, and the change passes this rule, fixed before the run: with the gate's environment, `cargo check -p serde -v` in a worktree under the repo and in the main checkout give the same artifact names, and the full gate passes in a worktree.

**Open checks (not done):**
- No gate command uses `--target`, and no test that runs `cargo` depends on the config `rustflags`. Done 2026-11-23: a search of `scripts/`, `src/` and `tests/` finds no `RUSTFLAGS` or `rustflags` outside `scripts/gate_pool_log.py` (it only records the names) and `scripts/slot-pool.sh`. `scripts/build-windows.sh` is the one script with `--target`; it does not lease, but `with-slot.sh` could run it, so the decision makes it drop the flags (case R6).
- The share of a full gate that the split costs. Not measured.

**Experiments, after the proposal:**
- E14e: `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS` adds to the files' lists instead of replacing them: 3 mold flags, 1 of 4 names shared. It does not reach the windows-gnu build (0 flags with it and without it). So only `RUSTFLAGS` or `CARGO_ENCODED_RUSTFLAGS` replace.
- E15, end to end through the new lease: the main checkout and a nested worktree, 4 of 4 `serde` names in common; the nested worktree with `CODESCOUT_GATE_RUSTFLAGS=off`, 1 of 4.
- E16: the one failure of the first gate (`server_exit_record`, SIGTERM) fails 3 of 80 direct runs of its binary, 1 of 40 with the new variable unset. It is the open bug of 2026-11-22; the change does not cause it.
- The full gate on the rebased tree: all four lanes exit 0.

**Adopted as:** [[2026-11-23-a-lease-sets-cargo-encoded-rustflags-once-from-the-checkout]], with one change: `CARGO_ENCODED_RUSTFLAGS` (a flag with a space is safe in it), read from the checkout's own `.cargo/config.toml` instead of written into the script.

## Closed

Adopted as the decision named in the Adopted-as line, merged in 5d5687058 with the full gate green on the rebased tree. The decision differs on one point: it exports CARGO_ENCODED_RUSTFLAGS, read from the checkout's own config file.
