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

**2026-12-27: the hashing is no longer the cost.** The anchor cache of `1b26c0069` took it to about 3% of the root view. A stack sample of the installed binary (687 samples) gave: loading every entry of every box 39%, `suspects_by_box` 39%, most of it reading and parsing the same entry files a second time.

Repaired on `perf/box-root-relations`: Markdown is parsed only for a text with a labelled `[[`, the root ledger is loaded and judged once, and the judge takes the entries that the listing loaded. CPU of one `box --json` (user and system, median of 15, runs of the two binaries alternated, machine not idle):

| Repository | Before | After |
|---|---|---|
| codescout (range 1.03 to 2.14 before, 0.76 to 2.00 after) | 1.73 s | 1.45 s |
| a private repository of 1,700 entries | 0.82 s | 0.64 s |
| claude-plugins | 0.33 s | 0.25 s |

`box --json`, `decisions`, `timeline`, `check` and `list` printed the same bytes with both binaries in six repositories.

**Left, by size, from a sample after the first two repairs (411 samples, this repository):**
1. The derived index copied into memory when a commit or an edit put it behind: about 20%, and nothing when it is current. This is a likely cause of the wide range above; not proven.
2. `ReadDoor::judge`, the path check of each file: about 14% here and 24% in the private repository, where the scratch boxes add to it. It is a security gate, so a cheaper form needs a decision.
3. Child `git` processes: about 11%.

The target of 0.5 s is not reached.
