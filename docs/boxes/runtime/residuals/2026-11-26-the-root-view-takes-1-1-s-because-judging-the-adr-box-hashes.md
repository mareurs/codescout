---
kind: entry
status: open
title: The root view takes 1.1 s because judging the adr box hashes 68 anchor targets, 58 of them symbol anchors, 11 ms each
created: 2026-11-26
entry_kind: residual
log:
- '2026-11-26 open created codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
status_since: 2026-11-26
---

**Open.** `codescout box` (the root view) took 0.30 s until 2026-11-27 and takes about 1.1 s since `33cb94411` and `53db281c9`: the root now judges every collection that holds a judged entry, so its hot counts include suspect entries (the old root passed an empty flag map).

Measured on this repository (release build, median of 10, installed binary):

- Root view: 0.30 s before, 1.3 s with one listing per box, 1.1 s with one listing for all boxes (`53db281c9`).
- `codescout box adr` alone: 0.82 s in the old and the new binary. The judgement of `adr` is 792 ms: 754 ms hashing 68 anchor targets (about 11 ms each) and 38 ms loading documents.
- `laws`: 20 targets hashed in 24 ms (about 1.2 ms each).

`adr` holds 58 symbol anchors (`path#symbol`) in 39 files. Each symbol anchor cuts its text with `extract_symbols_from_text` on the whole file (`src/librarian/lifecycle/anchor/mod.rs`, `symbol_text`), and `hash_in_worktree` (`timeline/load.rs`) builds a `Loader` and reads the file per target. The cost per parse is inferred, not profiled.

Ideas, none tried: cache the parsed symbols of a file for the length of one judgement (at most 19 of 58 parses saved, about 0.2 s); build the `Loader` once per judgement; skip the symbol parse when the file's hash did not change since the anchor was written (the file hash is a cheap pre-check, but an anchor stores the symbol's hash, not the file's); cache hashes across calls keyed by file size and mtime.

Re-measured 2026-12-08: median 1.09 s of 10 runs (1.06 to 1.14 s), installed binary, so the cost is unchanged. Done when the root view of this repository takes under 0.5 s with the same hot counts, or the cost is accepted in writing. Cited by: `docs/boxes/runtime/residuals/2026-11-22-small-defects-in-the-anchor-and-timeline-verbs-found-by-the.md` (the per-call `Loader` item).
