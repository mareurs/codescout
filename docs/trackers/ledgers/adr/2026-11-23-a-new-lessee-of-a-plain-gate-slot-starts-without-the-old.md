---
kind: entry
status: adopted
title: A new lessee of a plain gate slot starts without the old incremental state, and a leased slot without old test pins
closed: 2026-11-23
confidence: medium
created: 2026-11-23
entry_kind: proposal
log:
- '2026-11-23 proposed created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
- '2026-11-23 proposed -> adopted codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
status_since: 2026-11-23
---

**Decision:** The slot pool frees what a slot no longer needs, in two steps at every lease: (1) in a leased slot it removes the `.cli_doc-pin-*` links of `debug/`, and (2) when a lease changes the lessee of a slot of the plain mode, it removes the `incremental/` directories at the moment `slot_evict_foreign_members` removes the foreign units, and leaves `deps/`, `build/` and `.fingerprint/`. A slot of the constant-path mode (made by `scripts/in-canon-ns.sh`) is never touched by step 2. A switch, `CODESCOUT_SLOT_GC=off`, turns both off. Not decided here: a removal of the files that no gate lane refers to (the live-set collection).

**Scope:** `scripts/slot-pool.sh` (`lease_evict_lessee` and `slot_evict_foreign_members`; the marker that `scripts/in-canon-ns.sh` leaves in a slot) and its test in `tests/gate-slot.sh`. `scripts/worktree-remove.sh` is not changed, and the removal of a worktree is not the trigger: the change of lessee is, and the pool sees it at the lease whatever way a worktree went. The RAM tier is not covered (it has its own idle rule and a smaller `CARGO_PROFILE_DEV_DEBUG`).

**Context:** Measured 2026-11-23 on the machine "ripper" (see E7 in [[2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so]] and the recipe [[2026-11-23-read-a-leased-gate-slot-against-the-live-set-of-the-gate]]). The size of a slot is its live set, about 38 GB, and `incremental/` is 16.6 GB to 19.3 GB of it. In the plain mode the incremental state belongs to the absolute source path (a new checkout rebuilt every workspace unit in 140.7 s, against 31.0 s at an unchanged path, E4 and E5), so a new lessee does not use it. The `.cli_doc-pin-*` links were 3.15 GB to 4.30 GB (7% to 11% of a slot): `tests/cli_doc.rs` removes only the ones older than 6 hours, and a lease makes the slot single-run, so a pin that another run holds does not exist. `lease_evict_lessee` already removes the foreign workspace units at that moment, and the lessee stamp holds the whole checkout path. E12 (2026-11-23, two plain slots run at the same time on the same three commits, a new worktree per phase, the four build commands of the gate without their tests): the first build of a new lessee takes the same time with the old `incremental/` and without it. Round 1 on `19b05b5ff`, kept (22.3 GB) against dropped: 554 s against 549 s (clippy 104 and 102, 100 and 105; test builds 173 and 169, 175 and 175). Round 2 on `9da5c6380`, with the roles swapped, dropped against kept (9.3 GB): 458 s against 456 s (91 and 92 and 132 and 143, against 92 and 93 and 130 and 141). The size is the other half: after one build the dropped slot holds 9.3 GB of `incremental/`; the slot that kept its 9.3 GB held 18.6 GB after the next lessee change (a second session was added), and the older slot held 22.3 GB at the start of both its phases (it did not grow between them). So dropping frees 9 GB to 13 GB per slot in these runs; whether a kept state grows without bound is not shown. The load of the machine was 24 to 63 (other sessions), and each pair ran at the same time.

**Alternatives considered:**
- A removal in `scripts/worktree-remove.sh`: it sees only the removals that go through it.
- A removal of every file outside the live set at the end of a green gate: about 6.7 GB (14%) of a plain slot, near 0 in a constant-path slot; it needs the live set, which costs a `--message-format=json` run of the six build commands, and a lane that the gate gains later would lose its files. Kept for later, after a measurement that Cargo rebuilds a removed file.
- A lower size ceiling (now 49,152 MB): it empties a whole slot and the run that follows builds cold.
- The pins in `TMPDIR`: `link()` fails with EXDEV there (the comment in `tests/cli_doc.rs`).
- Removing `incremental/` only when the lessee's directory no longer exists (the first form of this proposal): E12 shows the first build of a new lessee does not use the old state, so waiting for the directory to go buys nothing and leaves the 9 GB to 13 GB in place meanwhile.
- Removing `incremental/` in a constant-path slot: the next lessee uses that state there (31.0 s against 140.7 s, E4 and E5), so those slots are left alone.

**Built:** 4a2c57503 (`scripts/slot-pool.sh`, `scripts/in-canon-ns.sh`, `tests/gate-slot.sh` cases R5, 18 checks). Four mutations of the code each make a case fail (no marker check 1, no pin removal 3, removal at every lease 2, no `.fingerprint` check 2). The full gate was green in a worktree (631 s), and in it the lease removed 33 pin links and one incremental directory of a RAM slot; on a disk slot of 18.6 GB the lease took 3.8 s with the eviction. The rebase onto 8 newer commits of `experiments` touched none of the three files and was not gated again. Status stays proposed until the operator adopts it.

**Revisit when:** a measurement shows the first build of a new lessee slower without the old `incremental/` (E12 did not, in two rounds); a lessee comes back to a path and builds slower than before; the plain mode is no longer used.

## Closed

**Adopted as:** [[2026-11-23-a-lease-of-a-gate-slot-removes-the-test-pins-and-a-plain]]

The operator adopted it on 2026-11-23 after the build (4a2c57503), the four caught mutations and the green gate; the open points are kept in the decision.
