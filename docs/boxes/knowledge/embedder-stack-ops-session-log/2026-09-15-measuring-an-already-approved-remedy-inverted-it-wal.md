---
kind: entry
status: done
title: Measuring an already-approved remedy inverted it — `wal_checkpoint` reports busy in a row callers discard
closed: 2026-09-15
created: 2026-09-15
entry_kind: win
status_since: 2026-09-15
archived: 2026-11-30
---

## W-3 — Measuring an already-approved remedy inverted it — `wal_checkpoint` reports busy in a row callers discard

**Valid:** dated 2026-09-15

**Observed:** 2026-09-15, reviewing PR #20. Found that `rebuild_artifact_vec_v2_at_dim` backed the catalog up with `std::fs::copy` of a `journal_mode = WAL` database, which omits the `-wal` sidecar. Proposed the obvious remedy to the operator — `PRAGMA wal_checkpoint(TRUNCATE)` before the copy — **and they approved it.** Then measured it before writing it.

**Pattern:** treat an approved remedy as a hypothesis until it has been run. The measurement took two minutes in a scratch SQLite database and inverted the fix:

| remedy | with ONE concurrent reader holding a transaction |
|---|---|
| `PRAGMA wal_checkpoint(TRUNCATE)` | returns `(busy=1, log=100, checkpointed=100)` — **incomplete** |
| `VACUUM INTO` | complete snapshot, **51/51 rows** |

`wal_checkpoint` reports `busy = 1` *in its result row* rather than failing. `catalog.db` is shared by every codescout process on the machine — 6 sessions in this checkout at the time — so busy is the ORDINARY case here, not the edge one. Shipped `VACUUM INTO`, whose failure is an error rather than a discarded row.

**Counterfactual — and it is worse than "the fix would not have worked".** A caller runs `wal_checkpoint` through `execute_batch`, which **discards result rows**. The approved fix would therefore have produced the *same stale backup* as the bare `fs::copy`, while adding a step that reads as diligence — a `PRAGMA` call sitting above the copy, which any later reader would take as the WAL problem already being handled. The bug file for this defect is tagged `cluster/record-asserts-an-unchecked-completion` ([[ic-8-record-asserts-an-unchecked-completion:IC-8]]), so the approved remedy would have reproduced the exact class it was fixing, one level down, inside its own fix. That is recorded on [[ic-8-record-asserts-an-unchecked-completion:IC-8]]'s `**Members:**` field, because the next person will reach for `wal_checkpoint` too.

**Confirming data points:**
1. The backup staleness itself was measured, not reasoned: 51 rows visible to the live connection, **1** row in the `fs::copy`. The live catalog at the time was 420 MB with a 4.2 MB `-wal` written seconds earlier, so the exposure was real rather than theoretical.
2. The mutation is the discriminator: reverting the production path to `std::fs::copy` reds the new test (`left: 0, right: 1`) while the pre-existing `write_embeddings_v2_migration_backs_up_file_backed_catalog` stays **green** — it asserts a file whose NAME matches and never opens it.
3. `VACUUM INTO`'s one real constraint was checked too: it refuses inside an open transaction. That error is propagated rather than falling back to a copy, because a rebuild that destroys vectors must not proceed on a backup that cannot restore.

**Why this is a win and not merely a fix:** the operator had already approved the wrong remedy, and nothing downstream would have caught it — not the gate, not CI, not the existing test. The only thing between the approval and shipping it was running it once.

**Promote-when:** pairs with `F-1` in this same ledger (*asserted root cause before measuring*). Two datapoints now for one discipline in opposite directions — `F-1` is measuring before **diagnosing**, this is measuring before **remedying**. A third would justify promoting *"measure the remedy, not only the diagnosis"* into CLAUDE.md.

**Index row:** | W-3 | 2026-09-15 | high | measure-the-remedy-not-only-the-diagnosis | The approved fix (`wal_checkpoint`) would have shipped the same stale backup while reading as diligence; measuring it inverted the remedy to `VACUUM INTO` | validated |
