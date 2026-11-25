---
kind: entry
status: fixed
title: codescout doctor --fix prune_missing --root <dir> deletes at once and ignores --confirm, although the help says every fix is a dry run until --confirm
closed: 2026-11-23
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
- '2026-11-23 open -> fixed codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
status_since: 2026-11-23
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

**Fix:** the `Some(_)` arm of `run_fix` now has the same `confirm` gate as the batch arm. Without `confirm` it counts the rows with `count_dead_root`, answers `mode: dry_run` with `would_prune` and a hint, and deletes nothing. With `confirm` it deletes and answers `mode: applied` with `pruned`.

**Tests added:** `prune_missing_with_root_is_a_dry_run_without_confirm` and `prune_missing_with_root_and_confirm_deletes_and_reports` in `src/librarian/tools/doctor.rs`. Before the fix both failed on `mode` being null (the first would also have deleted the rows). After the fix the 37 tests that match `prune` pass.

## Fix provenance

- **SHA:** 018f1ce31b4354931c213f835f6339ff57cd5952 (experiments)
- **patch-id:** 1c8264c72c976d84262c85d1b79d29831e485792

## Closed

Fixed by the commit in Fix provenance: the single-root arm of prune_missing now previews until confirm=true. Two tests cover both halves; both were red before the fix.
