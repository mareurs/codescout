---
kind: entry
status: accepted
title: A lease of a gate slot removes the test pins, and a plain slot loses its incremental state when its lessee changes
anchors:
- scripts/slot-pool.sh#slot_drop_incremental sha256:af08be99c1cbf350761eccce9983891e6219ff5d64384a25326ad02e125f23bf
- scripts/slot-pool.sh#slot_drop_pins sha256:81b88fe244511bcf105e20cc05ed1a1fde107f14ef515c6c2e628d28d2803e5a
- scripts/in-canon-ns.sh sha256:dd58aad4ee1a65e9fd6bce25901f6430041074271725be8457ccb689e82c532d
confidence: med
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
- '2026-12-26 accepted confirmed codescout:d7bb952c-854e-4a61-8f9d-89bcca1a06b1'
- '2026-12-30 accepted confirmed codescout:114124ef-892b-42e3-9fc2-3cc571b3d63d'
status_since: 2026-12-30
---

**Decision:** A lease of a gate slot removes what the slot no longer needs, in two steps: (1) `slot_drop_pins` removes the `.cli_doc-pin-*` links of the slot at every lease, and (2) `slot_drop_incremental` removes the `incremental/` directories of a plain slot when the lease changes its lessee, in the same pass as the eviction of the foreign units. A slot made by `scripts/in-canon-ns.sh` carries the marker `.codescout-canon-path` and keeps its incremental state. `CODESCOUT_SLOT_GC=off` turns both steps off.

**Scope:** `scripts/slot-pool.sh` (`lease_evict_lessee`, `slot_evict_foreign_members`) and the marker that `scripts/in-canon-ns.sh` writes; the cases R5 of `tests/gate-slot.sh`. `scripts/worktree-remove.sh` is not changed, and the removal of a worktree is not the trigger: the change of lessee is. The RAM tier gets the pin step and the same incremental step (its slots hold little of either). Not decided here: the removal of the files that no gate lane refers to (about 14% of a plain slot, near 0 in a constant-path slot, E7), and the size of `incremental/` of a slot whose lessee never changes.

**Context:** Measured 2026-11-23 on the machine "ripper". The size of a slot is its live set, about 38 GB, and `incremental/` is 9 GB to 22 GB of it (E7). In the plain mode the incremental state belongs to the absolute path of the source, so a new checkout does not use it: E12 ran two plain slots at the same time on the same commits, one with the old `incremental/` and one without, and the first build of a new lessee took 554 s against 549 s and, with the roles swapped, 456 s against 458 s. A slot made by the constant-path mode is the exception: its next lessee builds at the same path and uses the state (31.0 s against 140.7 s, E4 and E5). The `.cli_doc-pin-*` links were 3.15 GB to 4.30 GB (7% to 11% of a slot): `tests/cli_doc.rs` removes only those older than 6 hours, and a lease makes a slot single-run. The record of the measurements is [[2026-11-23-a-new-lessee-of-a-plain-gate-slot-starts-without-the-old]] and [[2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so]]. The marker `.codescout-canon-path` is written by the wrapper that [[2026-11-23-the-gate-may-run-at-one-constant-path-in-nested-namespaces]] decides, so this decision keeps the incremental state of a slot only because that wrapper exists.

**Alternatives considered:**
- A removal in `scripts/worktree-remove.sh`: it sees only the removals that go through it, and E12 shows the trigger is the change of lessee.
- A removal only when the directory of the lessee is gone: the old state does not help the next lessee, so waiting buys nothing.
- A removal of every file outside the live set at the end of a green gate: kept for later; it needs the live set of the build commands and a measurement that Cargo rebuilds a removed file.
- A lower size ceiling (49,152 MB): it empties a whole slot and the run that follows builds cold.
- The pins in `TMPDIR`: `link()` fails with EXDEV there.

**Consequences:**
- Easier: a plain slot holds about 9 GB less to 13 GB less; no pin links accumulate; the lease took 3.8 s on a slot of 18.6 GB.
- Harder: a lessee that comes back to a path after another lessee has used the slot starts without its old incremental state (E12 saw no cost for a new lessee; a returning one was not measured); one more marker file to keep with the constant-path mode.

**Open points, kept on purpose:**
- The marker is written by the wrapper after the lease. The first wrapper run in a plain slot therefore loses the state of the plain mode at its own lease, which is intended; a slot that is switched back to plain keeps its marker and its state.
- The rebase onto 8 newer commits before the merge was not gated again.

**Revisit when:** a measurement shows a new lessee slower without the old `incremental/`; a lessee comes back to a path and builds slower than before; the plain mode is no longer used; the live-set removal is proposed.

## Reaffirmed

2026-12-26: Checked at 285fd4a7e. `slot_drop_incremental` still removes the state of a plain slot when its lessee changes; the function now takes a reason, for a second caller. What this entry left open, the size of `incremental/` in a slot whose lessee never changes, is now bounded for disk slot 1 only, the slot that keeps incremental state: over 16384 MiB (CODESCOUT_SLOT_INCR_LIMIT_MB) the state goes at the next lease.

2026-12-26: Checked at 28a19a782. This replaces the limit named in the paragraph above: CODESCOUT_SLOT_INCR_LIMIT_MB is gone. The ceiling of a disk slot is 15360 MiB (it was 49152), and a slot over it loses `incremental/` first and is emptied only when it is still over. The decision itself stands. The objection to a lower ceiling under Alternatives (the run that follows builds cold) was made for slots of about 38 GB; since the build settings of 2026-12-15 the largest of 613 runs was 13935 MiB, so the ceiling is above what a run needs.

2026-12-30: Checked at 1a0e62376. `slot_drop_incremental` now finds the profile directories with `slot_profiles`, so it also works in the target layout of cargo 1.101, which has no `.fingerprint/`; when it removes the state, and what keeps it, is unchanged. The pins stay where `slot_drop_pins` looks: cargo 1.101.0 still gives `CARGO_BIN_EXE_*` as `<profile>/<binary>`. `scripts/in-canon-ns.sh` changed in c05a2f475 and still writes the marker.

## Relations

**Relates to:** [[2026-11-23-the-gate-may-run-at-one-constant-path-in-nested-namespaces]]
