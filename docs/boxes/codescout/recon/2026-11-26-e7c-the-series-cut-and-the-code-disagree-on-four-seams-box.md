---
kind: entry
status: done
title: 'e7c: the series cut and the code disagree on four seams (box worktree refusal, old-row upkeep, rekey_prefix, the opt-in line)'
closed: 2026-12-24
created: 2026-11-26
entry_kind: friction
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The STATE line of memory `artifact-identity-state` cuts E7c as "gate, switch and old write arms go; `move`/`rekey_prefix` as file ops" and E7d as "overlay and box worktree refusals go". The code at `d32df15c4` differs on four seams:
1. The box worktree refusals test only the write gate: `refuse_box_write_in_a_worktree` (`src/tools/memory/intent.rs:532`, `doc.derived_writes_open`) and `worktree_write_refusal` (`src/cli/boxes/write.rs:673`, `derived_writes_off_in_env`). When the gate goes they have no condition left, so they leave with E7c-1, not E7d.
2. The derived arms still write old rows: `old_row::ensure_old_row` and `refresh_old_row_if_present` (`src/librarian/tools/old_row.rs`), `lifecycle_anchors::write_anchors`. `ensure_old_row` forks a shadow row through `worktree::resolve_write_target`. That is the overlay, E7d, so it stays in E7c-1.
3. `rekey_prefix::call` reads and writes catalog rows only (`rekey::rekey_prefix_rows`, `artifact::get`). "As a file op" is a redesign (headings plus citations in files), not a deletion. `mv::call` is 635 lines.
4. `cutover export` does not write the opt-in line `/.codescout/derived.db*`; the opt-in is a `.gitignore` line committed by hand (`derived::guard::opted_in`, `IGNORE_LINE`). Reads still branch on it (`derived_checkout`, 640 hits in 71 files; E7e). Production contexts are `DerivedSource::Checkout`; tests default to `Absent`, so every inline test that writes today runs on the old arm (about 400 tests in the seven writer files).

**What I did:** Scoped E7c-1 as: the gate becomes a refusal with a remedy (no old arm to fall back to), the switch and `WriteResolution::OldArm` go, the old arm bodies and their tests go, the box worktree refusals go, the `Access` collapse goes. Old-row upkeep in the derived arms and the overlay stay for E7d. `rekey_prefix`, `move`, `gather`, `graft` are E7c-2.

**Worth keeping:** A series cut written from a decision list (D8, D11) misses what the code makes dead as a side effect. Grep the callers of a gate before assigning the checks that hang on it to a later slice.

## Closed

The work it describes has ended. E7c series cut; landed. (src/librarian/catalog/ no longer exists (e6b8d3df1))
