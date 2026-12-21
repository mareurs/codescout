---
kind: entry
status: accepted
title: 'Contention between sessions is cut at the artifact: one file per record, an owner on each shared resource, leased build trees'
anchors:
- scripts/with-slot.sh sha256:28a3a4852b4e701ca6dafe2ba276d03f993f199952c076f2e6a080b74489558c
confidence: med
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-27 accepted confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-11-28 accepted confirmed codescout:40319392-8617-4398-a098-928546ea9349'
- '2026-12-20 accepted confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
- '2026-12-21 accepted confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
source: migrated from docs/adrs/2026-09-02-isolate-what-is-cheap-own-what-is-shared.md on 2026-11-23
status_since: 2026-12-21
---

**Decision:** Contention between the sessions of one checkout is cut at the artifact, not at the checkout: a record that every work stream writes lives in a file of its own, not on a shared line and not under an id taken from a shared counter; a resource that stays shared carries an owner record written inside its own lock; and `target/` is a pool of build trees leased to one command at a time, not a tree per session.

**Scope:** The ledgers and trackers of the repository, the project write lock, the shared staging index, and the build trees of the gate and of targeted test runs. Not covered: whether a session works in a linked worktree (the 2026-09-02 rule against per-session worktrees no longer holds; see What no longer holds). Not covered either: a flat tracker under `docs/trackers/` that still holds many records in one file, which keeps the shared-file shape until it moves into a box.

**Context:** Decided 2026-09-02, as a proposal; its first piece shipped on 2026-09-07. Measured on 2026-09-02, by distinct `Session-Id` trailers per file over one day: `docs/trackers/issue-clusters.md` had 16 sessions and 53 commits, three times the next file, and 35 of the 53 commits changed only registry bookkeeping (`**Members:**`, `**Promotes to:**`, index rows, high-water marks). Git isolation cost 43 MB (the shared object store); build isolation cost 29 GB for each worktree's `target/`. Sessions are not durable units: compaction, `/clear` and resume re-mint a session's name, and only the session id survives. A guard fires only after the work it invalidates. The 2026-09-02 text named four layers: (1) per-session spool files folded into the ledger by one writer, with ids allocated at fold time; (2) owner fields on the model of `.git/session-stage-log`; (3) `target/` isolated per feature-matrix lane; (4) the tail serialized by a build lock. Layers 1 to 3 hold, in forms other than the ones it named, and layer 4 is the lease of layer 3. No spool or fold step was built.

**What no longer holds:** The 2026-09-02 text also decided "do not adopt per-session worktrees as the general remedy", on a cost of 29 GB of `target/` each and on the ledgers staying shared. The cost premise went on 2026-09-24 (`9d755a16c`): the per-session build trees gave way to one leased pool that every checkout of the machine leases from, so a linked worktree builds in a pool slot and not in a tree of its own. On 2026-11-21 (`f7852c214`) the operator made the linked worktree the place where branch work commits on targeted tests and gates once, at integration (`docs/RELEASE.md:359`, `:373`; the gate timing was superseded on `2026-12-20` by [[2026-12-20-the-full-gate-runs-once-per-release-on-experiments-a-branch]], `8b21ace67`: the full gate now runs once per release on `experiments`). What stays of the old rule: a worktree is not the remedy for ledger contention (one file per record is), and `docs/RELEASE.md:405` still weighs a worktree per task, not per policy.

**Alternatives considered:**
- More guards on the shared files. Lost as the primary strategy: two correct pre-commit guards had an empty intersection (`docs/issues/archive/2026-09-01-two-correct-pre-commit-guards-have-an-empty-intersection.md`), and a guard whose remedy text prints only on refusal never reached the commit that needed it. Guards stay right for the tail.
- Serialize every writer. Lost: it discards the reason to run several sessions. Kept for a build tree only, where the resource is singular: a slot has one lessee.
- Per-session worktrees as the remedy for contention. Lost on 2026-09-02: 29 GB each for a 43 MB problem, the ledgers stay shared, and an unpinned read can answer for the wrong tree with no scope (a populated `symbols` result from the wrong tree was measured that day).
- A spool with fold-time ids (the 2026-09-02 layer 1). Not built: one file per record reached the same end with no fold step and no unfolded inbox to lose.

**Consequences:** Now easier: two sessions that file two records touch two files; a refused write names its holder and how long it has held the lock; a build tree is reused by whichever run comes next, so disk does not grow per session. Now harder: no single file shows a class's members or a box's entries, so a reader runs a query; an owner record is trustworthy only when it is written after its lock is taken and cleared before the lock is released, and a new shared resource must copy that order or its owner field can lie; a slot shared by checkouts needs the eviction of another checkout's workspace units on a lessee change, which costs the next build.

**Change scenarios absorbed:** A new kind of record that every work stream writes: it is a box with one file per entry. A new shared lock: it copies the order of the write lock's holder record. More concurrent sessions or worktrees: the pool serves them from leased slots, bounded by size, count and idle time.

**Revisit-when:** A file outside the boxes crosses about 8 distinct sessions in one day (a new head). The live sessions per checkout fall below about 3, where guards alone are proportionate. A shared resource is found whose owner record is written outside its lock.

**Evidence:** As of 2026-11-23:
- One file per class: `tests/issue_clusters.rs:137` (`LEDGER_DIR = "docs/trackers/issue-clusters"`; the doc comment at `:127-136` records the split of 2026-09-02 as a pure relocation, made because the one file was the 16-session head), mirrored by `scripts/pre-commit-ledger-counts.py:102`.
- One file per entry: `src/librarian/lifecycle/naming.rs:101-111` (`entry_stem`): a dated box key is `<YYYY-MM-DD>-<slug>` of the title, so a new entry takes no number from a shared file.
- Owner records: `src/agent/write_guard.rs:229-308` (`acquire`) writes the holder record after the flock is taken (`:301`), and `WriteGuard::drop` (`:33-47`) clears it (`:44`) before the unlock (`:45`); a refusal reads "write lock held by <holder>" with the time held (`:280-288`). The record is the sidecar `.codescout/write.lock.holder` (`holder_record_path`, `:202-204`), not the lock file, because a Windows lock is mandatory. `scripts/post-index-change-stage-log.sh` records which session staged each blob in the shared index.
- Leased build trees: `scripts/slot-pool.sh:5-11`: a run takes the lowest-numbered free slot and holds a `flock` on it until it exits, so a tree is reused by the next run "rather than kept per session" (keying on the session id had left 323G in 17 trees on 2026-09-24); `slot_evict_foreign_members` (`:588`) clears another checkout's workspace units when the lessee changes. `scripts/with-slot.sh:119-121` leases a slot for one command.

## Reaffirmed

2026-11-27: Checked src/agent/write_guard.rs at the bytes on 2026-11-28. The owner-record rule holds: write_holder_record runs after the flock is taken, WriteGuard::drop clears the record before the unlock, the refusal reads "write lock held by <holder>" with the time held, and the record is the sidecar .codescout/write.lock.holder. acquire is now a wrapper around acquire_named(LockFile::Write, ...), so the Evidence line numbers are older than the code. A second lock, checkout.lock with checkout.lock.holder (E6b-R22, f555b6422), follows the same pattern. The decision is unchanged.

2026-12-20: Checked `scripts/with-slot.sh` at the bytes. The decision holds: the script still leases a pool slot with `lease_gate_target` before it runs the command. Changed: `tmp_marker_above` moved to `scripts/slot-pool.sh`, which the script now sources before the `CARGO_TARGET_DIR` shortcut, and a `cargo` command runs `sccache_server_fix` first. One reference above is overtaken: "gates once, at integration" (`docs/RELEASE.md`) became "the gate runs once per release" by operator decision on 2026-12-20 (8b21ace67). That changes when the gate runs, not how build trees are leased.

2026-12-21: Checked scripts/with-slot.sh diff (8a26850a5..333608a5b: manifest_outside_checkout, sccache_server_fix, use_test_tmp_base); leased-slot contention decision stands unchanged.
