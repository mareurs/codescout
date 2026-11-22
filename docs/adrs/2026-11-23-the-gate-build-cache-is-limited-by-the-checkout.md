---
id: '13bd458675f5b256'
kind: adr
status: proposed
title: ADR-2026-11-23 — The gate's build cache is limited by the checkout, not by the configuration
owners:
- marius
tags:
- gate
- build-cache
- incremental
- sccache
topic: gate-build-cache
---

# ADR-2026-11-23 — The gate's build cache is limited by the checkout, not by the configuration

## Status

Proposed. It is not accepted. The decision depends on experiment E5 (below), which has not run.

It rests on measurements of 2026-11-23 on the machine "ripper" (64 cores, peer sessions running). Each build timing is one run unless the text says more. The scripts that made them are the entries of the box `debug` (`codescout box debug`).

## Context

`scripts/gate.sh` runs six cargo commands in one leased `CARGO_TARGET_DIR`: clippy on the `local-embed` set, clippy on the lean set, nextest on the lean set, nextest on the default set, and one doctest run for each test lane. The light Python lane runs beside them.

`lease_gate_target` (`scripts/slot-pool.sh`) hands that directory out from one of two tiers.

- **RAM tier**: ext4 on zram. A kept lease sets `CARGO_PROFILE_DEV_DEBUG=line-tables-only` and `CARGO_INCREMENTAL=0`, to keep a slot small.
- **Disk tier**: btrfs under `~/.cache/codescout-gate`. It sets neither variable, so workspace crates build incrementally.

Three layers already exist. `.cargo/config.toml` makes cargo call `sccache`. The pool leases a slot to one run at a time. When a lease changes lessee, `slot_evict_foreign_members` removes the fingerprint of every workspace unit.

The operator asked on 2026-11-23 for a cache with an internal key per configuration, shared between runs with the same key, so that the gate compiles only the diff. The operator also said that changes to libraries are rare. That second statement is not measured here.

## What was measured

### The gate, as it runs (`scripts/gate_runs.py`, 68 runs, 2026-11-21 to 2026-11-23)

| Lane (median seconds) | RAM tier, 35 runs | Disk tier, 32 runs |
|---|---|---|
| total | 570 | 664 |
| clippy | 159 | 215 |
| lean | 191 | 216 |
| default | 204 | 234 |
| Python (beside the others) | 203 | 204 |

The runs came from 26 checkouts, 49 of them in linked worktrees. The log splits time by lane. It does not split a lane into compile time and test time.

### Leases (`gate-pool.log`, 2319 leases, 2026-11-21 09:33 to 2026-11-23 01:12)

A lease "changes lessee" when its checkout differs from the previous lease of the same slot.

| Caller | Leases | Changed lessee |
|---|---|---|
| `gate.sh` | 108 | 64 (59%) |
| `with-slot.sh` (targeted test runs) | 2211 | 1051 (48%) |

At each lease the log records `gens_codescout`, the number of generations of the `codescout` unit in the slot. Over all leases the median is 19 and the maximum is 61.

### Build steps (default features, `cargo test --workspace --no-run --timings`)

| Step | RAM tier (no incremental) | Disk tier (incremental) |
|---|---|---|
| One-line edit of `src/lib.rs`, same checkout | 116.1 s | 32.9 s and 36.3 s |
| Revert of that edit | 118.4 s | 32.6 s and 29.2 s |
| One-line edit of one test file | 0.8 s | 0.8 s and 0.9 s |
| First build after the lessee changed | 151.8 s (4 units were present) and 122.1 s (lessee not checked) | 135.5 s |
| Same content, new path, same slot (E4) | not run | 140.7 s |

The unit `codescout "lib" (test)` sets the wall time: 115.7 s, with the rlib `codescout` at 44.5 s. Each of the 66 test binaries relinks in 2 to 4 s after the rlib. An earlier explicit-incremental run on a disk target with `sccache` off took 38.3 s for the one-line edit and 172.6 s cold.

### Other facts

- **Unit identity does not depend on the path.** Cargo hashes a workspace member by its path relative to the workspace root. The header of `slot_evict_foreign_members` says so and cites a measurement of 2026-10-17. In E2 the executable hashes of a build at a canonical path and at the real path were the same.
- **Freshness depends on mtime.** In E2, a checkout whose files were older than the slot's last build printed `Finished` after 0.3 s to 0.4 s with no `Compiling codescout` line. It differs from the built one in 13 files under `src/`, `Cargo.toml` and `Cargo.lock`. This is the hazard that the eviction exists to close. E2 did not run the tests of that build.
- **`sccache` cannot cache the dominant unit.** A revert to a source state that was built before gave 426 Rust hits and still 118 s for `lib (test)`. `sccache` reports bin, proc-macro and incremental compiles as not cacheable.
- **A mount namespace breaks the `sccache` server.** The server runs outside the namespace and cannot see a bind mount. The first E2 run stopped with `Failed to write dep-info`.
- **`trim-paths` is not stable here.** Cargo 1.99.1 answers `feature trim-paths is required`.
- **A reflink clone is not free to use.** A 16.1 GiB target cloned in 1.0 s on btrfs. The first no-op build in the clone took 60.3 s. A one-line edit there took 47.5 s. The RAM pool is ext4, which has no reflink support. This was not tried on the pool.
- **Space.** A RAM slot held 143 executables of 9.77 GiB in 13.9 GiB. 5.6 GiB of those were not the newest variant of their target. That count does not separate stale builds from the lean and default builds that both belong. One 292 MiB test binary held `.strtab` 97.5 MiB, `.text` 57.1 MiB, `.debug_*` about 95 MiB and `.symtab` 11.7 MiB.

## Decision

**Keep the leased slots. Add no per-configuration cache key and no cloned base tree. Run experiment E5 first. If a constant source path lets incremental state survive a change of lessee, build every checkout at that path. If it does not, change nothing.**

The rule for E5 is fixed before the run. It passes when the first build after a lessee change, with identical content, takes 60 s or less on the default lane (E4 took 140.7 s). The threshold is a choice of the author. The operator may change it. The same holds for the 25% in the revisit list.

If E5 passes, the eviction stays until a test shows that a touch of the checkout's tracked files closes the same hole. The test builds two different commits in one tree and compares the outputs, as the 2026-10-17 toy workspace did.

## Why not a key per configuration

Cargo already keeps configurations apart inside one tree. The names of the units carry a hash of features, profile and flags, so the lean, default and clippy units sit side by side in one slot. A key per configuration would index what cargo indexes.

What blocks reuse is the checkout. E4 held the content and the slot fixed, changed only the path, and the build took as long as a full build. Reuse fails at the checkout, and a key does not reach it.

## Alternatives considered

- **A. A base tree per key, cloned by reflink for each lease (the operator's proposal).** Rejected for now. The clone is cheap, but the first build in it took 60.3 s with no change, and E4 shows that the state is not reused across checkouts. The RAM tier is ext4 and would need a different mechanism. A clone becomes cheap to add once cross-checkout reuse works.
- **B. `sccache` for the workspace crates, with `CARGO_INCREMENTAL=0` everywhere.** Rejected. It keys on content, so it serves only a build whose content was built before. It cannot cache `lib (test)`.
- **C. Incremental in the RAM tier.** Deferred. It would cut a rerun in the same checkout from about 116 s to about 33 s. It does nothing for the 59% of gate leases that change lessee. It costs space: the incremental directory was 5.7 GiB of 16.1 GiB in one disk target.
- **D. Split the `codescout` crate, so a diff touches fewer units.** Not evaluated. It is the change that would give "compile only the diff" at crate level. The size of the crate was not measured here. Reopen it if E5 fails.
- **E. Build at a constant path in a private mount namespace (E5).** Chosen as the experiment. It needs a `sccache` server of its own in the namespace.
- **F. Change nothing.** Valid if E5 fails.

## Consequences

**Now easier**

- The scope is narrow. One experiment decides the direction.
- If E5 passes, the cost of the first build in a new checkout can fall for the 59% of gate leases and the 48% of targeted runs that change lessee.

**Now harder, if E5 passes**

- Every gate runs in a mount namespace. Tools that read the real checkout path inside it may differ. This is not measured.
- The `sccache` server must start inside the namespace and stop after it.
- The lessee stamp of the slot must use the real checkout, not the constant path.

## Change scenarios absorbed

- A new worktree for each task, which the log shows (54 checkouts leased in 40 hours), must not pay a full workspace build.
- A targeted test run in a new checkout (1051 such leases) must not pay it either.
- A toolchain upgrade or a change of `Cargo.lock` must rebuild once and leave no dead variants behind. This scenario is not addressed by E5. It is the space problem below.

## Revisit when

- E5 has a result.
- `trim-paths` becomes stable in cargo. It may give a constant path without a namespace.
- The share of leases that change lessee falls below 25%.
- The `codescout` crate is split. Experiment D then costs less.

## Confidence

**Measured, with the scope above:** the lane medians, the lease counts, the build steps in the table, the hash equality in E2, the `sccache` failure, the `trim-paths` refusal.

**Inferred, and the weakest steps:**

- That the absolute source path is what stops rustc from reusing incremental state across checkouts. E4 shows the result. It does not show the cause. E5 tests the cause.
- That 33 s would hold for a diff of many files. The edits in the table are one line each.
- That the gain in the lean and clippy lanes resembles the gain in the default lane. Only the default build was timed.

**Falsifiable:** if E5 shows 60 s or less on the first build after a lessee change with identical content, the cause is the path. If it shows more, the cause lies elsewhere and the decision is "change nothing".

## Experiments

- **E5.** In a private mount namespace with its own `sccache` server (`SCCACHE_SERVER_PORT`), bind-mount worktree B at a constant path and build. Touch the files of worktree C, with the same commit. Bind-mount C at the same path and build in the same target. Compare the second build with the 140.7 s of E4.
- **E6.** Time each lane's build step separately in one slot, with `--timings`. This gives the compile share of clippy, lean and default.
- **E7.** After one gate on a clean slot, list the files that no lane of that gate touched. This gives the stale share that bounds a garbage collection.

## Related levers, not decided here

These affect space, not the reuse of compiled units.

- **Stale variants.** A slot keeps old generations (median 19). A bound per tree, or removal of old variants when the toolchain or `Cargo.lock` changes, would limit the growth. E7 measures the room for it.
- **Symbols in test binaries.** In a 292 MiB RAM-slot binary, symbols and debug data were more than half. Stripping them would cost panic backtrace names. It was not measured on gate time.

## References

- `scripts/gate.sh`, `scripts/slot-pool.sh` (`lease_gate_target`, `slot_evict_foreign_members`), `scripts/gate_runs.py`, `.cargo/config.toml`.
- Memories `research/gate-speed-20261101` and `research/gate-ram-tier-calibration-20261101` (the lane times of 2026-11-01 and the RAM tier figures).
- `docs/conventions/gate-ram-tier.md`, `docs/conventions/gate-ordering.md`.
- `docs/adrs/2026-09-02-isolate-what-is-cheap-own-what-is-shared.md` (layer 3: `target/` per lane).
- Box `debug`: the build-timing, timing-report, target-breakdown and reflink-clone recipes.
