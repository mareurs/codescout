---
kind: entry
status: proposed
title: The gate builds at one constant path in nested namespaces, so a new checkout reuses the leased slot's incremental state
confidence: medium
created: 2026-11-23
entry_kind: proposal
log:
- '2026-11-23 proposed created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
revisit_by: 2026-12-07
source: migrated from docs/adrs/2026-11-23-the-gate-build-cache-is-limited-by-the-checkout.md on 2026-11-23
status_since: 2026-11-23
---

**Decision:** Keep the leased build slots and their eviction, add no per-configuration cache key and no cloned base tree, and run the cargo commands of each lease at one constant source path and one constant target path, in nested user and mount namespaces with a `sccache` server of their own; the lease and its eviction stay outside the namespaces, with the real checkout path, and the inner namespace maps the real uid back.

**Experiments:** The old record dates its measurements 2026-11-23, on the machine "ripper" (64 cores, peer sessions running); each build timing is one run unless stated. X and A are two commits that differ in 13 files under `src/` (682 insertions, 80 deletions), with the same `Cargo.toml` and `Cargo.lock`.
- E1: not named in the old record. E3: not named in the old record; the timing recipe [[2026-11-22-time-a-cargo-build-in-four-steps-cold-no-op-one-line-lib]] says its filed copy ran in E3 and E4 on the disk tier.
- E2 (done): the executable hashes of a build at a constant path and at the real path were the same. A checkout whose files were older than the slot's last build printed `Finished` after 0.3 s to 0.4 s with no `Compiling codescout` line, though it differed in 13 files (the false-fresh hazard that the eviction closes); E2 did not run the tests of its build. Its first run used the host's `sccache` server, which cannot see a bind mount, and stopped with `Failed to write dep-info`.
- E4 (done): same content, new path, same slot, with the eviction: 140.7 s.
- E5 to E5e (done): builds at a constant path in a private mount namespace (`unshare -Urm`), with the recipe [[2026-11-22-build-at-a-constant-path-in-a-private-mount-namespace]]. c1, cold build of X: 188.2 s. c2, X in a new checkout, no eviction: 31.0 s. d1, X to A, no eviction: 96.0 s. d2, A to X, no eviction: 84.2 s. k1 (E5d), A to X with files two days old, no touch: 96.2 s, and the hash of the lib test binary changed. h1 and h2 (E5c), X to A with files two days old: 90.5 s without a touch, 30.5 s after a touch. m1 and m2 (E5e), with the production eviction (73 units in 0.4 s), lease and eviction outside the namespace: 79.3 s and 78.2 s.
- E6 (answered in part by E8): the `Finished` lines give a time for each build step of each lane; per-unit data would still need `--timings`.
- E7 (pending): after one gate on a clean slot, list the files that no lane of that gate touched, which gives the stale share that bounds a garbage collection. It measures space and does not decide this proposal.
- E8 (done): three full runs of `./scripts/gate.sh --check` on linked worktrees in disk slots, with the recipes [[2026-11-23-run-the-full-gate-in-nested-namespaces-at-a-constant-path]] and [[2026-11-23-uid-0-in-a-user-namespace-changes-what-tests-see-nest-a]]. Control, X, no namespace: 660 s, the six commands green. X in the namespaces after a warm-up with A: 455 s (clippy 117, lean 163, default 170, Python 131), every lane faster, and one test red in each test lane: `cli_py::a_state_directory_owned_by_another_user_is_refused_before_anything_is_made_in_it` asserts `owned by uid 0`, and in the namespaces the real root shows as uid 65534. The warm-up, A in the namespaces: 629 s, two tests red (the same test and `server_exit_record::a_server_that_is_sent_sigterm_writes_that_into_its_slot`, cause not known).
- E9 (pending): change that test to read the owner of `/` from the file, then run the gate in the namespaces on a new commit, twice, in one slot. Expect six green commands. Look again at `server_exit_record`.

**Decides when:** E5's rule, fixed before its run: the first build after a lessee change, with identical content, takes 60 s or less (the threshold was the author's choice). It took 31.0 s, against 140.7 s in E4. E9 passes only if all six gate commands are green in the namespaces after the change of that one test; the old record revisits the proposal if the gate is then not green, or not faster. Acceptance waits for the operator and for E9. The old record names no date for E9: the `revisit_by` of 2026-12-07 was chosen at the migration, 14 days after it.

**Scope:** The build trees of `scripts/gate.sh` and `scripts/with-slot.sh` on this machine's leased pool (`scripts/slot-pool.sh`), both tiers. Not covered: the space of a slot (stale variants, symbols in test binaries), which other levers address; a machine with unprivileged user namespaces disabled; CI.

**Context:** Decided 2026-11-23. Filed as a proposal, from measurements that day. The operator asked for a cache with an internal key per configuration, shared between runs with the same key, so that the gate compiles only the diff; the operator also said that changes to libraries are rare, which is not measured. The gate runs six cargo commands in one leased `CARGO_TARGET_DIR`; over 68 runs from 2026-11-21 to 2026-11-23 the median total was 570 s on the RAM tier (35 runs) and 664 s on the disk tier (32 runs). Of 108 gate leases, 64 (59%) changed lessee; of 2211 targeted-run leases, 1051 (48%). In a leased slot the unit `codescout "lib" (test)` sets the wall time of a default build (115.7 s; a one-line edit of `src/lib.rs` took 116.1 s on the RAM tier, which builds without incremental, and 32.9 s and 36.3 s on the disk tier). Cargo already keeps configurations apart inside one tree (unit names hash features, profile and flags), so a key per configuration would index what cargo indexes. What blocked reuse is the source path: E4 and E5e both evicted a leased slot's fingerprints and built the same kind of diff, at 140.7 s and 78 s to 79 s; their target histories differ too, so the path is the most likely cause, not a proven one. `sccache` cannot cache the dominant unit (a revert to a state built before gave 426 Rust hits and still 118 s for `lib (test)`), and `trim-paths` is not stable in cargo 1.99.1.

**Alternatives considered:**
- A base tree per key, cloned by reflink for each lease (the operator's proposal). Rejected for now: a 16.1 GiB target cloned in 1.0 s on btrfs, but the first no-op build in the clone took 60.3 s, and the RAM tier (ext4) has no reflink. A clone may be worth adding later, to bound space.
- `sccache` for the workspace crates, with `CARGO_INCREMENTAL=0` everywhere. Rejected: it keys on content, so it serves only content built before, and it cannot cache `lib (test)`.
- Incremental in the RAM tier. Deferred: it would cut a same-checkout rerun from about 116 s to about 33 s; the incremental directory was 5.7 GiB of 16.1 GiB in one disk target, so it needs its own measurement of slot size.
- Split the `codescout` crate, so a diff touches fewer units. Not evaluated: even with incremental reuse, `lib (test)` took 83 s to 93 s for a diff of 13 files. Reopen it when the gain of this proposal is in use and the lib build is still the longest unit.
- Change nothing. Valid, but it leaves 59% of gate leases and 48% of targeted runs at the full cost.

**Consequences:** Now easier: the first build in a new checkout can reuse the slot's incremental state, and the eviction still protects against a stale unit; the lease, the eviction and the pool stay as they are, and the cargo commands run under `unshare`. Now harder: every cargo command of `gate.sh` and `with-slot.sh` must run inside the namespaces, or the paths differ and the reuse is lost; a single user namespace is not enough (its uid is 0, and tests that refuse root or expect a permission error fail), so the inner namespace is required; files of other users, root included, show as uid 65534; test binaries bake `CARGO_MANIFEST_DIR` (about 50 test files use it), so a binary run by hand outside the namespaces finds the constant path absent; the next lease can start while the last lease's `sccache` server still holds the lock descriptor (not isolated); each lease needs its own free `sccache` port, and two servers then write the shared cache directory at times (not measured); user namespaces must stay enabled for the user.

**Change scenarios absorbed:** A new worktree for each task (54 checkouts leased in 40 hours) pays the diff, not a full build. A targeted test run in a new checkout (1051 such leases) pays the same. A toolchain upgrade or a change of `Cargo.lock` rebuilds once; the dead variants it leaves behind are a space problem this proposal does not address.

**Revisit-when:** E9 fails: the full gate is not green in the namespaces after the test change, or it is not faster. `trim-paths` becomes stable in cargo (it may give a constant path without a namespace). The share of leases that change lessee falls below 25% (the author's threshold). The `codescout` crate is split.

**Unanchored:** a proposal: no code implements the namespaces yet, so it records no anchor; the code it would change is named under Evidence.

**Evidence:** As of 2026-11-23:
- `scripts/slot-pool.sh:687` (`lease_gate_target`), `:794` (`lease_evict_lessee`), `:588` (`slot_evict_foreign_members`); a kept RAM lease sets `CARGO_PROFILE_DEV_DEBUG=line-tables-only` and `CARGO_INCREMENTAL=0` (`:758-759`), and the disk tier sets neither.
- `tests/cli_py.rs:1566-1568`: the test that E8 found red asserts the text `owned by uid 0`.
- The figures are in the tables of the old record as of commit `4cd546156` (its `source` names it) and in the recipes of the box `debug` named under Experiments.

**Confidence basis:** Medium. Measured: the lane medians, the lease counts, the build steps, the hash equality in E2, the `sccache` failure and its fix, the `trim-paths` refusal, the effect of the eviction in E5e. Inferred: that the source path is the cause (E4 and E5e support it, with different target histories); that the gain in E8 is steady (one pair of runs, in two slots with different histories); that the gate is green in the namespaces once the one test is changed (E9 has not run); that the `server_exit_record` failure in E8-1 does not come from the namespaces; that a diff of many commits behaves like the 13-file diff.
