---
kind: entry
status: dropped
title: The slot pool removes the pins of a leased slot and the incremental state of a plain slot whose lessee is gone
closed: 2026-11-23
confidence: medium
created: 2026-11-23
entry_kind: proposal
log:
- '2026-11-23 proposed created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
- '2026-11-23 proposed -> dropped codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
status_since: 2026-11-23
---

**Decision:** The slot pool frees what a slot no longer needs, in two steps that `slot_tend` runs at every lease: (1) in a leased slot it removes the `.cli_doc-pin-*` links of `debug/`, and (2) in a free slot of the plain mode whose lessee stamp names a directory that no longer exists, it removes the `incremental/` directories and leaves `deps/`, `build/` and `.fingerprint/`. A slot of the constant-path mode (made by `scripts/in-canon-ns.sh`) is never touched by step 2. A switch, `CODESCOUT_SLOT_GC=off`, turns both off. Not decided here: a removal of the files that no gate lane refers to (the live-set collection).

**Scope:** `scripts/slot-pool.sh` (`slot_tend`, and the marker that `scripts/in-canon-ns.sh` leaves in a slot) and its test in `tests/gate-slot.sh`. `scripts/worktree-remove.sh` is not changed: a worktree also goes by `git worktree remove` by hand, by `rm`, or under `~/.codex/worktrees`, and the pool finds a gone lessee by itself at the next lease. The RAM tier is not covered (it has its own idle rule and a smaller `CARGO_PROFILE_DEV_DEBUG`).

**Context:** Measured 2026-11-23 on the machine "ripper" (see E7 in [[2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so]] and the recipe [[2026-11-23-read-a-leased-gate-slot-against-the-live-set-of-the-gate]]). The size of a slot is its live set, about 38 GB, and `incremental/` is 16.6 GB to 19.3 GB of it. In the plain mode the incremental state belongs to the absolute source path (a new checkout rebuilt every workspace unit in 140.7 s, against 31.0 s at an unchanged path, E4 and E5), so after the lessee's directory is gone nobody can use it, and the next lessee overwrites it. The `.cli_doc-pin-*` links were 3.15 GB to 4.30 GB (7% to 11% of a slot): `tests/cli_doc.rs` removes only the ones older than 6 hours, and a lease makes the slot single-run, so a pin that another run holds does not exist. `slot_tend` already walks every free slot under its lock for the `keep` and `idle` reasons, and a lessee stamp holds the whole checkout path (`slot_evict_foreign_members`). Not yet measured: that the first build of a new lessee is not slower when the old `incremental/` is gone (E12).

**Alternatives considered:**
- A removal in `scripts/worktree-remove.sh`: it sees only the removals that go through it.
- A removal of every file outside the live set at the end of a green gate: about 6.7 GB (14%) of a plain slot, near 0 in a constant-path slot; it needs the live set, which costs a `--message-format=json` run of the six build commands, and a lane that the gate gains later would lose its files. Kept for later, after a measurement that Cargo rebuilds a removed file.
- A lower size ceiling (now 49,152 MB): it empties a whole slot and the run that follows builds cold.
- The pins in `TMPDIR`: `link()` fails with EXDEV there (the comment in `tests/cli_doc.rs`).
- Removing `incremental/` when the lease changes lessee: it throws away the state that a returning lessee at the same path, or a constant-path lessee, can use.

**Revisit when:** E12 shows the first build of a new lessee slower without the old `incremental/`; a lessee returns to a path whose state step 2 removed; the plain mode is no longer used.

## Closed

Replaced by [[2026-11-23-a-new-lessee-of-a-plain-gate-slot-starts-without-the-old]]. E12 showed that the first build of a new lessee does not use the old incremental state, so the trigger is the change of lessee, not the loss of the lessee directory, and the title of this entry no longer fits.
