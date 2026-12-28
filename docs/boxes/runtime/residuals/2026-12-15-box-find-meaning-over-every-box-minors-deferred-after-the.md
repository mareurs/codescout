---
kind: entry
status: open
title: 'box find --meaning over every box: minors deferred after the 2026-12-15 review'
created: 2026-12-15
entry_kind: residual
log:
- '2026-12-15 open created codescout:b234005c-d739-4920-8432-b11d2aa3cb10'
status_since: 2026-12-15
---

Merged on experiments at bef9d0334 (spec `docs/superpowers/specs/2026-12-14-box-find-meaning-over-every-box-design.md`; ledger `docs/sdd/2026-12-14-box-find-meaning-over-every-box/fml-progress.md`).

- M1: `rows_asked` in `src/memory/intent/boxes.rs` reserves room for 3 files that are not entries, not 3 per box. With many boxes a query can show fewer than `limit` entries while the scope says more may match. Size the room with `3 * boxes.len()`.
- M2: the key-less meaning path skips `root::refusal`: a live box keyed by a core verb is refused by the sync key-less `find`, not by `find --meaning`.
- M3: the many-box note "N files do not parse: codescout box check" does not name the box; the text `find_over` names each box with its count.
- M4: `ManyDoor` in the `read.rs` tests sends `abs_path` and non-stem keys, which the real door never does, so those tests exercise only the `abs_path` branch of `item_path`.
- The worktree note says `<key>` for the key-less call. Gone 2026-12-28: a worktree asks the main checkout itself.
- The text fallback leaves out closed entries, as for one box; the scope line says so. Gone 2026-12-28 with the text fallback.
- A longest word that starts with `-` is read as a flag by `find_args`. Gone 2026-12-28 with the text fallback.
- Rank quality was not measured: the debug binary has another embedding model identity. The release binary answered in 0.88 s for 48 boxes with 5 hits.

**Done when:** each item is fixed or the operator decides to keep it.
