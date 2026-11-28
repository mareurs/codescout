---
kind: entry
status: done
title: 'BL-42: DATA REPAIR: rows live in a body and in no params row, so params-based queries miss them'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-42
**Task:** DATA REPAIR: entry rows exist in a tracker body and in no params row, so entry_filter and every params-based query miss them — codescout half is the 6 WIN rows
**Status:** done
**Phase:** 2
**Bug:** [[2026-08-18-no-check-detects-a-body-that-has-run-ahead-of-params]]
**Next:** DONE 2026-08-18. Repaired via artifact_augment(merge=true, params_path=...) built programmatically from the existing 29 rows + the 6 body table rows, verified doctor params_behind_body 2 -> 1 (remaining hit is mirela's SI-59..68, handed off). While diffing body vs params to build the repair, found a SECOND defect on the same tracker: 7 rows (WIN-1, WIN-4, WIN-5, WIN-20, WIN-27, WIN-28, WIN-29) existed in both sides with DIFFERENT content -- WIN-28/WIN-29 held an earlier open/wrong-root-cause snapshot while the body had the later fixed/correct one. Repaired via 7 update_entry calls; re-diffed all 35 rows field-by-field afterward, zero mismatches remain. Filed as its own bug ([[2026-08-18-no-check-detects-a-params-row-stale-relative-to-its-body]], mitigated) since no doctor check -- params_behind_body included -- detects this class: existing-row content drift, not row absence.

### BL-42 — DATA REPAIR: rows live in a body and in no params row, so params-based queries miss them
**open, scoped to codescout 2026-08-18.** Surfaced by [[2026-11-26-bl-40-every-drift-check-asks-whether-the-body-kept-up-with:BL-40]]'s `params_behind_body` on its first live run, so this is the fix proving itself rather than fresh breakage.

**Ours:** `windows-platform-support.md` WIN-30, WIN-32..WIN-36 (6 of 35). Left stale on purpose at an earlier session close so the new check had something true to find; that duty is discharged.

**Corrected on two counts 2026-08-18, both found by trying to execute the repair rather than by re-reading the filing.**

- **Severity is LOWER than filed.** The heading above and the original text said the ids could be reissued. They cannot, today: `append_entry` allocates `params_next.max(body_max + 1)`, and `body_max` folds in the very rows this check reports — it would mint `WIN-37`. `append_entry`'s own comment says so outright (*"Folding the body's max in makes the reissue impossible instead of silent"*). Reissue becomes possible only after a compaction moves those rows to an archive companion, and this ledger carries no committed `entry_high_water_WIN`, so that is the real risk — conditional, not current. The present harm is query invisibility plus a committed body that disagrees with the catalog.
- **Difficulty is HIGHER than filed.** It is not 6 `append_entry` calls. Neither `append_entry` (which overwrites `entry["id"]` with its own allocation) nor `update_entry` (which patches an existing row and never changes the row count) can create a row at a GIVEN id. The repair needs the wholesale write — `artifact_augment(merge=true, params={issues: […all 35 rows…]})`, or the CLI's `--params @<file>` past the inline budget. **Build the full array programmatically, not by hand:** a params patch replaces the collection, and re-typing 29 existing rows is exactly the transcription risk that took another tracker from 19 entries to 1.

Verify: `doctor` `params_behind_body` 2 → 1.

**Handed off:** `mirela/backend-kotlin/docs/trackers/solver-invariants.md` SI-59..SI-68 (10 of 68) — never reported by any surface before [[2026-11-26-bl-40-every-drift-check-asks-whether-the-body-kept-up-with:BL-40]]. Same two corrections apply to it. Recorded here only so the finding is not lost with this queue's scope change; it will be solved in that repo.

**Codescout half DONE 2026-08-18.** Built the full 35-row array programmatically — the existing 29 read back from `params`, the 6 missing rows parsed mechanically from the body's own `## Issue index` table (never hand-retyped) — and wrote it via `artifact_augment(merge=true, params_path=...)`. Verified `doctor` `params_behind_body` 2 → 1; the remaining hit is mirela's, per the handoff above.

**A second, distinct defect surfaced while building that diff.** Comparing the body table against params row-for-row (not just by id, but field-by-field) found **7 rows present on both sides with different content**: `WIN-1`, `WIN-4`, `WIN-5`, `WIN-20`, `WIN-27` had a stale pre-archive `ref`; `WIN-28` and `WIN-29` were worse — `params` held an earlier `open` snapshot with a superseded root-cause summary, while the body already carried the resolved `fixed` story. A canonical `entry_filter={"status":{"eq":"open"}}` query — the exact pattern this tracker's own augmentation prompt recommends — would have surfaced two closed issues as open, with the wrong explanation. Repaired via 7 `update_entry` calls (safe: every row already existed, no wholesale rewrite needed) and re-verified by diffing all 35 rows field-by-field — zero mismatches remain. Filed separately as `docs/issues/archive/2026-08-18-no-check-detects-a-params-row-stale-relative-to-its-body.md` (id `640c4fc65a64461c`, `mitigated`): the seven rows are fixed, but nothing detects this class of drift — a row present on both sides with disagreeing fields — so it can recur the next time a body table is edited without a matching `update_entry`.
