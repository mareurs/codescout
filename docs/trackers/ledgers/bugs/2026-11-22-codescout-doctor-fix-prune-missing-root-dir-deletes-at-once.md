---
kind: entry
status: open
title: codescout doctor --fix prune_missing --root <dir> deletes at once and ignores --confirm, although the help says every fix is a dry run until --confirm
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
status_since: 2026-11-22
---

**Summary:** The CLI `codescout doctor --fix prune_missing --root <dir>` (no `--confirm`) deletes the catalog rows under the root at once. Its help says: "Every fix is a DRY RUN until `--confirm`". A caller who runs it to preview loses the rows.

**Symptom:** On 2026-11-22 at 23:51:13 I ran `codescout doctor --fix prune_missing --root /dev/shm/kl-K9qI --json` with no `--confirm`. It printed `{"fix":"prune_missing","root":"/dev/shm/kl-K9qI","pruned":{"artifact_rows":2,"commit_rows":0}}`, with no `mode` field. A `doc get` of the two ids at 23:50:53 found both rows. A `doc get` at 23:51:20, before any `--confirm` call, found none. The usage log (`.codescout/usage.db`, rows 418499 to 418528) holds the sequence. A call with `--confirm` afterwards printed `pruned: 0`.

**Reproduction:** `git rev-parse HEAD` = 1398a3c087ad213982e8f2a0681e6b6034e46ff4. Make a catalog row with a path under a root that does not exist. Run the command above without `--confirm`. Then run `codescout call doc '{"action":"get","id":"<id>"}'`.

**Root cause:** `src/librarian/tools/doctor.rs:2202-2205`, in `run_fix`: the `Some(_)` arm of `match root` ("Single-root path (unchanged behaviour)") calls `prune_dead_root` and never reads `confirm`. Only the batch arm (`None`, line 2214) checks `!confirm` and previews. The tests at `doctor.rs:19079` and `doctor.rs:19170` call `prune_missing` with no `root`, so no test covers the single-root arm. The comment at `doctor.rs:2556-2561` says that a preview and its apply must share one loop, so that they cannot disagree. Established by reading the code and by the usage-log sequence. I did not run it again, because the rows are gone.

**Evidence:** the output and the log rows above. The deleted rows were the two stray rows that the operator had just approved for deletion, so no wanted row was lost. Their ids, now dead on purpose:

```
63bd39fd2ea4fd6f
51b5e95f985cd90a
```

**Fix:** not made. Give the single-root arm the same `confirm` gate as the batch arm, with the same `mode: dry_run` answer, and add a test with a `root`.

**Tests added:** none.

**Resume:** write the failing test (`fix: prune_missing`, `root` set, no `confirm`: expect `mode == "dry_run"` and the row still in the catalog), then add the gate.
