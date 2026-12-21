---
kind: entry
status: accepted
title: The gate may run at one constant path in nested namespaces through scripts/in-canon-ns.sh, as an opt-in
anchors:
- scripts/in-canon-ns.sh sha256:81d22f8fc80d942be69fc4d6ce9fa10c06f0a79bcb846977895279f97dffbfec
confidence: med
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
- '2026-11-23 accepted confirmed codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
status_since: 2026-11-23
---

**Decision:** The gate may run its cargo commands at one constant source path and one constant target path, in nested user and mount namespaces, through `scripts/in-canon-ns.sh` under `scripts/with-slot.sh`; this is opt-in, the leased slots and their eviction stay as they are, and no per-configuration cache key and no cloned base tree are built.

**Scope:** The build trees of `scripts/gate.sh` and `scripts/with-slot.sh` on this machine's leased pool (`scripts/slot-pool.sh`), both tiers. The lease and its eviction run outside the namespaces, with the real checkout path. The wrapper is a script that a caller starts; `scripts/gate.sh` and `scripts/with-slot.sh` are unchanged, so no caller changes unless it starts the wrapper. Not decided: making the wrapper the default of the gate (it needs its own decision and a look at the open point below). Not covered: the space of a slot (stale variants, symbols in test binaries), a machine with unprivileged user namespaces disabled (the wrapper then runs the command at the real path and says so on stderr), and CI.

**Context:** Measured 2026-11-23 on the machine "ripper" (64 cores, peer sessions running). A reused slot keeps its rustc incremental state only when the absolute source path is the same; a new linked worktree has a new path, so its first build rebuilt every workspace unit (E4: 140.7 s for the same content). At a constant path the same build took 31.0 s (E5) and a real diff of 13 files took 78 s to 96 s (E5, E5e). Full gate, same commit, same tier, new checkout: 455 s in the namespaces against 660 s without (E8). Paired and at the same time, on three real commits: 91 s, 99 s and 177 s less with the wrapper (E10). Six gate commands green, twice in one slot and once more on a new commit, with the test of the owner of `/` reading the owner from the file (E9). The measurement and its limits are in [[2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so]].

**Alternatives considered:**
- A key per configuration with a shared base tree and a reflink clone: the first no-op build of a clone took 60.3 s on btrfs, and the cost that matters is the change of the checkout path, which a clone does not remove. Not tried on the RAM tier (ext4 on zram).
- `sccache` for the workspace crates: it cannot cache binaries, proc-macros or incremental builds, and it refuses an explicit `CARGO_INCREMENTAL`.
- Splitting the `codescout` crate: not evaluated; `lib (test)` still took 83 s to 93 s incremental.
- Removing the eviction of foreign units: it exists because a stale unit looked fresh once (measured 2026-10-17); it stays.
- A single user namespace: tests that refuse to run as root and tests that expect `Permission denied` fail as uid 0; the inner namespace maps the real uid back.
- The wrapper as the default of the gate: not chosen now, see Scope.

**Consequences:**
- Easier: the first gate in a new worktree of a reused slot costs about a diff, not a full rebuild.
- Harder: one more script to keep; one `sccache` server per run, which the wrapper stops at the end; the constant path `.cache/codescout-gate-canon/` under `$HOME` (created on demand at runtime by `scripts/in-canon-ns.sh`) is shared by every run of the wrapper, so two wrapper runs in two checkouts at the same time each have their own mount namespace. Not measured: E10 ran one wrapper run beside one plain run, never two wrapper runs at once.

**Open points, kept on purpose:**
- E10 had one red test in one wrapper run: `worktree_remove_script::the_worktree_remove_suite_passes`, case `stop_ends_a_c_compile_child_and_removes` (exit 5). The suite alone did not fail in 40 runs, 20 of them with the wrapper (E11). One failure in twelve wrapper test-lane runs is not explained, and it is not cleared.
- The false-fresh hazard of E2 (a checkout older than the slot printed `Finished` in 0.4 s) was not reproduced in later runs; the eviction closes it, and that is not proven for the wrapper beyond E5e and E8 to E10.
- The cause "the source path keys the incremental state" is the probable one, and E4 and E5e had different target histories.

**Revisit when:** the `worktree_remove` case fails again under the wrapper; a distribution disables unprivileged user namespaces; someone proposes the wrapper as the default of `scripts/gate.sh`; the `codescout` crate is split.

## Amendments

- 2026-11-23: `scripts/in-canon-ns.sh` now writes the marker `.codescout-canon-path` in the target directory before it starts the command (4a2c57503). The slot pool reads it and keeps the incremental state of such a slot when its lessee changes; a plain slot loses that state (see [[2026-11-23-a-lease-of-a-gate-slot-removes-the-test-pins-and-a-plain]]). The reason for the change: without the marker the main gain of the wrapper, the reuse of that state at the constant path, would be removed at each change of lessee. The decision stands: the wrapper is still opt-in and nothing else of it changed.
