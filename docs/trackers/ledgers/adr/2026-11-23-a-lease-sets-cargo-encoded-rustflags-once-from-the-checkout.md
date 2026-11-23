---
kind: entry
status: accepted
title: A lease sets CARGO_ENCODED_RUSTFLAGS once from the checkout's own config, so a worktree under the repo and the main checkout build the same hashes
anchors:
- scripts/slot-pool.sh#gate_rustflags_apply sha256:1869370ef0c15cba866c97419220bb603f0cd828301418e176745fe67ba5bc2a
- scripts/slot-pool.sh#gate_rustflags_once sha256:e05a6746683af117728ba216dcb17544a3c16c0129f808b7a2c91d29b02913a6
- scripts/build-windows.sh sha256:1469d976dfd2bf0b3557ae78d2152abae0ac8f064ec58d98fcafba9206f3bff9
confidence: medium
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
status_since: 2026-11-23
---

**Decision:** `lease_gate_target` (`scripts/slot-pool.sh`) calls `gate_rustflags_apply`, which exports `CARGO_ENCODED_RUSTFLAGS` with the `rustflags` that the checkout's own `.cargo/config.toml` sets for the host target (read by `gate_rustflags_once`), and the marker `CODESCOUT_GATE_RUSTFLAGS_SET`. A caller's `RUSTFLAGS` or `CARGO_ENCODED_RUSTFLAGS` wins, even when empty. `CODESCOUT_GATE_RUSTFLAGS=off` keeps the merge of the config files. `scripts/build-windows.sh` drops both names.

**Scope:** the leases of `scripts/gate.sh` and `scripts/with-slot.sh`, both tiers; the cases R6 of `tests/gate-slot.sh`. It exports nothing when the file has no host-target `rustflags`, or has a second source of them (`[build]` or a `cfg()` table), or when python3, rustc or the file is missing. It does not cover a plain `cargo` in a shell, CI, or a run with a preset `CARGO_TARGET_DIR`: `with-slot.sh` then runs the command without a lease (`exec "$@"`), so there is no export.

**Rests on:** [[2026-11-23-the-gate-may-run-at-one-constant-path-in-nested-namespaces]]

**Context (2026-11-23, machine "ripper"):** Cargo joins the `rustflags` arrays of every `.cargo/config.toml` on the way up from the working directory. A worktree under `<repo>/.worktrees/` met its own copy and the main checkout's copy, so `-C link-arg=-fuse-ld=mold` was on the rustc line twice. The flags are part of every unit's hash, so the main checkout and a nested worktree shared no artifact, registry crates included (0 of 1247 in E7). The measurements are in the proposal [[2026-11-23-the-gate-sets-rustflags-once-so-a-worktree-under-the-repo]] and the box `debug` entry "A worktree under the main checkout doubles the rustflags and changes every artifact hash".

**Alternatives considered:**
- `RUSTFLAGS` in the environment: it replaces the files' lists (E14d), but it needs the list as text, and a flag with a space breaks it. `CARGO_ENCODED_RUSTFLAGS` has the same effect and a safe separator.
- `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS`: it adds to the files' lists instead of replacing them (E14e: 3 flags, 1 of 4 names shared).
- Every gate run through `scripts/in-canon-ns.sh`: it also gives one list, but it was adopted as opt-in and needs user namespaces.
- Worktrees outside the repo tree: a convention change that many documents and scripts name.
- A copy of the flags in `slot-pool.sh`: it drifts from the config file. The value is read from the file instead.

**Consequences:**
- now easier: a lessee switch between the main checkout and a nested worktree rebuilds the diff, not everything; a slot holds one hash set, not two. End to end through the lease (E15): the main checkout and a nested worktree built 4 of 4 `serde` artifact names in common; with `CODESCOUT_GATE_RUSTFLAGS=off`, 1 of 4.
- now harder: the gate ignores `rustflags` in `~/.cargo/config.toml` (this machine has none); the first gate after the change rebuilt every slot it touched once; a lease costs one `rustc -vV` and one python3 start.

**Change scenarios absorbed:** a new worktree location under the repo; a second `.cargo/config.toml` above the checkout; a change of the flags in the config file (the lease reads them from there).

**Revisit-when:** the config file gets a `[build]` rustflags or a `cfg()` table (the lease then exports nothing and the split returns); Cargo changes how it merges arrays; the gate builds for a target other than the host.

Not built, and why: M3, the removal of the files that no gate lane refers to (the stale share of a slot, measured in E7: about 14% of a plain slot, near 0 in a constant-path slot). The split of hash sets that this decision removes is a likely source of most of that share, because one slot then kept two sets of the same crates. The stale share after this change is not measured. Revisit M3 when the E7 analyser (box `debug`, "Read a leased gate slot against the live set of the gate") shows more than 10% stale in a slot whose lessees alternate between the main checkout and a nested worktree.

**Evidence:** `scripts/slot-pool.sh#gate_rustflags_apply`, `#gate_rustflags_once`; `scripts/build-windows.sh` (the guard after the linker export); `tests/gate-slot.sh` section R6, 15 checks, 8 mutations caught. The full gate was green on the rebased tree (all four lanes exit 0, 2672 Python tests); the first gate of the change failed one test, `server_exit_record a_server_that_is_sent_sigterm_writes_that_into_its_slot`, which fails the same way without the new variable (3 of 80 runs of its binary, E16; the open bug of 2026-11-22). The last rebase before the merge, over 3 commits that touch none of these files, was not gated again.
