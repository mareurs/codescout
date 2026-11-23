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

Proposed. Experiments E5 to E5e and E8 have run. E8 ran the full gate in the new setup. It was faster on every lane and red on one test, whose failure comes from the namespace and not from the product. Acceptance waits for the operator and for experiment E9: a green run after the change of that test.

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

### Build steps in a leased slot (default features, `cargo test --workspace --no-run --timings`)

| Step | RAM tier (no incremental) | Disk tier (incremental) |
|---|---|---|
| One-line edit of `src/lib.rs`, same checkout | 116.1 s | 32.9 s and 36.3 s |
| Revert of that edit | 118.4 s | 32.6 s and 29.2 s |
| One-line edit of one test file | 0.8 s | 0.8 s and 0.9 s |
| First build after the lessee changed | 151.8 s (4 units were present) and 122.1 s (lessee not checked) | 135.5 s |
| Same content, new path, same slot (E4) | not run | 140.7 s |

The unit `codescout "lib" (test)` sets the wall time: 115.7 s, with the rlib `codescout` at 44.5 s. Each of the 66 test binaries relinks in 2 to 4 s after the rlib. An earlier explicit-incremental run on a disk target with `sccache` off took 38.3 s for the one-line edit and 172.6 s cold.

### Build at a constant path (E5 to E5e)

The build ran in a private mount namespace (`unshare -Urm`). The checkout and the target dir were bind-mounted at one fixed path each. `sccache` ran with a server of its own inside the namespace (`SCCACHE_SERVER_PORT`). The disk-tier settings applied: `CARGO_INCREMENTAL` unset, `sccache` on. The two commits, called X and A, differ in 13 files under `src/` (682 insertions, 80 deletions). `Cargo.toml` and `Cargo.lock` are the same.

| Step | Time |
|---|---|
| c1: cold build of X | 188.2 s (`lib (test)` 159.3 s) |
| c2: same commit X in a new checkout, no eviction | 31.0 s (`lib (test)` 30.3 s) |
| d1: X to A, a real diff, no eviction | 96.0 s |
| d2: A to X, a real diff, no eviction | 84.2 s |
| k1: A to X, files two days old, no eviction, no touch | 96.2 s, and the hash of the lib test binary changed |
| h1, h2 (E5c): X to A with files two days old, no eviction | 90.5 s without a touch, then 30.5 s after a touch of the tracked files |
| m1: X to A, with the production eviction (73 units in 0.4 s) | 79.3 s |
| m2: A to X, with the production eviction | 78.2 s |

For comparison, E4 (same slot, real path, eviction) took 140.7 s for a build of the same content.

In E5e the lease and the eviction ran outside the namespace, with the real checkout path, and only the build ran inside. The eviction therefore used the real path as the lessee.

### The full gate in nested namespaces (E8)

Three full runs of `./scripts/gate.sh --check` on linked worktrees, in disk slots. The lease and its eviction ran outside the namespaces, through `scripts/with-slot.sh`, with the real checkout path. Inside, an outer user and mount namespace made the two bind mounts. An inner user namespace mapped the real uid and gid back, with no capabilities. The three runs came one after another on a machine with other sessions running.

| Run | Total | clippy | lean | default | Python | Red tests |
|---|---|---|---|---|---|---|
| E8-3 control: X, no namespace, slot 1 | 660 s | 206 | 229 | 219 | 146 | none; the six commands are green |
| E8-2: X in the namespaces, after a warm-up with A, slot 2 | 455 s | 117 | 163 | 170 | 131 | one test, in each test lane |
| E8-1 warm-up: A in the namespaces, slot 2 | 629 s | 200 | 207 | 216 | 131 | two tests |

The builds, from the `Finished` lines of the logs, E8-2 against E8-3: clippy `local-embed` 55.6 s against 116 s, clippy lean 60.0 s against 88 s, lean test build 86 s against 137 s, default test build 94 s against 138 s. The control evicted 73 units at its lease. E8-2 evicted 294. The likely reason is that its slot held the units of the four cargo configurations of the earlier run (73 units each, about 294 in all). This was not checked.

The red test of E8-2 is `cli_py::a_state_directory_owned_by_another_user_is_refused_before_anything_is_made_in_it`. It passes in the control. It makes `/` the state directory and asserts the text `owned by uid 0` (`tests/cli_py.rs:1566`). In the namespaces the real root is an unmapped user and shows as uid 65534. The product refuses correctly with `owned by uid 65534, not by uid 1000`. The test assumes that root is uid 0. E8-1 also failed `server_exit_record::a_server_that_is_sent_sigterm_writes_that_into_its_slot`. It did not fail in E8-2. The cause is not known.

A first attempt of E8 ran with the outer namespace only, so the tests saw uid 0 even with capabilities dropped. It failed four tests: two `memory_write_history` tests, which refuse to run as root, and two `server_installs_librarian_hooks` tests (`Permission denied`). None of the four failed in the nested setup.

### Other facts

- **Unit identity does not depend on the path.** Cargo hashes a workspace member by its path relative to the workspace root. The header of `slot_evict_foreign_members` says so and cites a measurement of 2026-10-17. In E2 the executable hashes of a build at a constant path and at the real path were the same.
- **The false-fresh hazard exists, and one run did not reproduce it.** In E2 a checkout whose files were older than the slot's last build printed `Finished` after 0.3 s to 0.4 s with no `Compiling codescout` line, though it differed in 13 files. The eviction exists to close this hazard. In E5d (k1) a checkout with files two days old, built over a tree last built from another commit, compiled and changed the hash of the binary. The difference between the two runs is not explained. E2 did not run the tests of its build.
- **`sccache` cannot cache the dominant unit.** A revert to a source state that was built before gave 426 Rust hits and still 118 s for `lib (test)`. `sccache` reports bin, proc-macro and incremental compiles as not cacheable.
- **The `sccache` server must run in the namespace.** The first E2 run used the server of the host, which cannot see a bind mount. It stopped with `Failed to write dep-info`.
- **`trim-paths` is not stable here.** Cargo 1.99.1 answers `feature trim-paths is required`.
- **A reflink clone is not free to use.** A 16.1 GiB target cloned in 1.0 s on btrfs. The first no-op build in the clone took 60.3 s. A one-line edit there took 47.5 s. The RAM pool is ext4, which has no reflink support. This was not tried on the pool.
- **Space.** A RAM slot held 143 executables of 9.77 GiB in 13.9 GiB. 5.6 GiB of those were not the newest variant of their target. That count does not separate stale builds from the lean and default builds that both belong. One 292 MiB test binary held `.strtab` 97.5 MiB, `.text` 57.1 MiB, `.debug_*` about 95 MiB and `.symtab` 11.7 MiB.

## Decision

**Keep the leased slots and the eviction. Add no per-configuration cache key and no cloned base tree. Run the cargo commands of each lease at one constant source path and one constant target path, in nested user and mount namespaces with a `sccache` server of their own. Take the lease and its eviction outside the namespaces, with the real checkout path. The inner namespace maps the real uid back.**

The rule for E5 was fixed before the run: the first build after a lessee change, with identical content, takes 60 s or less. It took 31.0 s. The threshold was a choice of the author.

The measured effect on the default build after a lessee change:

- 78 s to 96 s for a real diff of 13 files, against 140.7 s without the constant path (E4).
- 31 s for identical content.

The second bullet is the best case. At gate level, E8 measured 455 s against 660 s for the same commit, with every lane faster. This is one pair of runs, in different slots, so a difference of a few tens of seconds is not a signal. A difference of 205 s is.

The touch rule that an earlier version of this ADR proposed is dropped. E5d did not show that it is needed, and E5e shows that the existing eviction keeps the reuse.

## Why not a key per configuration

Cargo already keeps configurations apart inside one tree. The names of the units carry a hash of features, profile and flags, so the lean, default and clippy units sit side by side in one slot. A key per configuration would index what cargo indexes.

What blocked reuse is the source path. E4 and E5e both evicted the fingerprints of a leased slot and built the same kind of diff. E4 took 140.7 s. E5e, at a constant path, took 78 s to 79 s. The two runs also differ in the history of the target, so the path is the most likely cause and not a proven one.

## Alternatives considered

- **A. A base tree per key, cloned by reflink for each lease (the operator's proposal).** Rejected for now. The clone is cheap, but the first build in it took 60.3 s with no change. It does not remove the cost of a changed path. The RAM tier is ext4 and would need a different mechanism. A clone may be worth adding later, to bound space.
- **B. `sccache` for the workspace crates, with `CARGO_INCREMENTAL=0` everywhere.** Rejected. It keys on content, so it serves only a build whose content was built before. It cannot cache `lib (test)`.
- **C. Incremental in the RAM tier.** Deferred. It would cut a rerun in the same checkout from about 116 s to about 33 s. It costs space: the incremental directory was 5.7 GiB of 16.1 GiB in one disk target. With the constant path it would also help a changed lessee. This needs its own measurement of slot size.
- **D. Split the `codescout` crate, so a diff touches fewer units.** Not evaluated. Even with incremental reuse, `lib (test)` took 83 s to 93 s for a diff of 13 files. A split is the change that would lower that. The size of the crate was not measured here. Reopen it when the gain of this ADR is in use and the lib build is still the longest unit.
- **E. A constant path through a mount namespace.** Chosen.
- **F. Change nothing.** Valid, but it leaves 59% of gate leases and 48% of targeted runs at the full cost.

## Consequences

**Now easier**

- The first build in a new checkout can reuse the incremental state of the slot, and the eviction still protects against a stale unit.
- The change is small. The lease, the eviction and the pool stay as they are. The cargo commands run under `unshare`.

**Now harder**

- Every cargo command of `gate.sh` and `with-slot.sh` must run inside the namespaces, or the paths differ and the reuse is lost. E8 ran the six gate commands there.
- A single user namespace is not enough. Its uid is 0, and tests that refuse to run as root or expect a permission error fail. The inner namespace is required.
- Files of other users, root included, show as uid 65534. One test asserts uid 0 and must read the owner from the file instead.
- The test binaries bake `CARGO_MANIFEST_DIR` into themselves. About 50 test files use it. E8 shows no failure from this. A binary run by hand outside the namespaces finds the constant path absent.
- The next lease can start while the `sccache` server of the last one still holds the lock descriptor. In the first E8 attempt the second run found the slot held. E8 waited 15 s between runs. This was not isolated.
- The `sccache` server starts in the namespace, on its own port, and stops with it. Two namespaces must not use the same port. Each lease needs a free one.
- User namespaces must stay enabled for the user. Here `unprivileged_userns_clone` is 1 and `unshare -Urm` worked.
- The shared `sccache` cache directory then has two servers writing to it at times. This was not measured.

## Change scenarios absorbed

- A new worktree for each task, which the log shows (54 checkouts leased in 40 hours), pays the diff and not a full build.
- A targeted test run in a new checkout (1051 such leases) pays the same.
- A toolchain upgrade or a change of `Cargo.lock` rebuilds once. This ADR does not address the dead variants that stay behind. That is the space problem below.

## Revisit when

- E9 fails: the full gate is not green in the namespaces after the test change, or it is not faster.
- `trim-paths` becomes stable in cargo. It may give a constant path without a namespace.
- The share of leases that change lessee falls below 25%. The threshold is a choice of the author.
- The `codescout` crate is split.

## Confidence

**Measured, with the scope above:** the lane medians, the lease counts, the build steps in the tables, the hash equality in E2, the `sccache` failure and its fix, the `trim-paths` refusal, the effect of the eviction in E5e.

**Inferred, and the weakest steps:**

- That the source path is the cause. E4 and E5e support it. Their target histories differ.
- That the gain in E8 is steady. It is one pair of runs, in two slots with different histories.
- That the gate is green in the namespaces once the one test is changed. The change has not run.
- That the failure of `server_exit_record` in E8-1 does not come from the namespaces. It did not repeat in E8-2.
- That a diff of many commits behaves like the 13-file diff.

**Falsifiable:** E8 asked for six green commands in the namespaces and a faster first build after a lessee change. The second part was met. The first was not: one test was red. E9 passes only if all six commands are green after the change of that test.

## Experiments

- **E5 to E5e. Done.** See the table.
- **E6.** Answered in part by E8: the `Finished` lines give a time for each build step of each lane. Per-unit data would still need `--timings`.
- **E7.** After one gate on a clean slot, list the files that no lane of that gate touched. This gives the stale share that bounds a garbage collection.
- **E8. Done.** See the table.
- **E9.** Change `a_state_directory_owned_by_another_user_is_refused_before_anything_is_made_in_it` to read the owner of `/` from the file. Run the gate in the namespaces on a new commit, twice, in one slot. Expect six green commands. Look again at `server_exit_record`.

## Related levers, not decided here

These affect space, not the reuse of compiled units.

- **Stale variants.** A slot keeps old generations (median 19). A bound per tree, or removal of old variants when the toolchain or `Cargo.lock` changes, would limit the growth. E7 measures the room for it.
- **Symbols in test binaries.** In a 292 MiB RAM-slot binary, symbols and debug data were more than half. Stripping them would cost panic backtrace names. It was not measured on gate time.

## References

- `scripts/gate.sh`, `scripts/slot-pool.sh` (`lease_gate_target`, `lease_evict_lessee`, `slot_evict_foreign_members`), `scripts/gate_runs.py`, `.cargo/config.toml`.
- Memories `research/gate-speed-20261101` and `research/gate-ram-tier-calibration-20261101` (the lane times of 2026-11-01 and the RAM tier figures).
- `docs/conventions/gate-ram-tier.md`, `docs/conventions/gate-ordering.md`.
- `docs/adrs/2026-09-02-isolate-what-is-cheap-own-what-is-shared.md` (layer 3: `target/` per lane).
- Box `debug`: the build-timing, timing-report, target-breakdown, reflink-clone and constant-path recipes.
