---
kind: entry
status: fixed
title: 'knowledge graph merge: box reads are 2 to 60 times slower, because each falls back to parsing every Markdown file when the derived index is one edit behind'
closed: 2026-12-25
created: 2026-12-24
entry_kind: bug
log:
- '2026-12-24 open created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
- '2026-12-25 open -> fixed codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
severity: high
status_since: 2026-12-25
---

**Blocks the install of the merge 1a9bbd303.** The installed binary (`99589bf36`) does not have it.

## Measured 2026-12-24

Two release builds, `99589bf36` (old) and `a6df4631b` (new), each in its own clone of this repository at `a6df4631b`. Median CPU seconds per call, old / new; 5 runs, 3 for the last column. The machine was loaded (load 16 to 45), so CPU time is given and not wall time. The runs alternate between the binaries, except in the last column, where old always ran first.

| verb | no index | index current | index one uncommitted edit behind |
|---|---|---|---|
| `box` | 4.6 / 16.5 | 3.9 / 5.2 | 4.8 / 26.6 |
| `box decisions` | 2.3 / 5.2 | 3.1 / 2.6 | 3.2 / 7.1 |
| `box find` | 0.6 / 3.3 | 0.7 / 2.2 | 0.7 / 4.2 |
| `knowledge/adr show` | 2.3 / 11.6 | 2.4 / 4.8 | 2.4 / 15.8 |
| `box check` | 0.2 / 11.4 | 0.3 / 3.0 | 0.3 / 18.0 |
| `quality/frictions check` | 0.5 / 3.1 | 0.6 / 1.8 | 0.5 / 4.7 |
| `quality/bugs check` | 9.3 / 6.8 | 9.6 / 5.7 | not run |

`quality/bugs list` did not change (0.1 s). A smaller consumer repository shows the same direction with a current index: `box` 1.1 / 1.5, `find` 0.3 / 0.7, one ledger `check` 0.7 / 3.5.

## Cause, read at the bytes

`load_kg_input_readonly` (`src/librarian/kg/hydrate.rs`) uses `derived.db` only when `open_if_current_readonly` answers. Otherwise `from_worktree` reads and parses every Markdown file of the repository, in each call. It is called from the read paths of `check`, `show`, the `find` ranking, `graph`, the hot view and the anchored delivery. One uncommitted edit is enough to make the index "not current", which is the usual state while sessions work.

Not measured: how the rest splits between hydration and `evaluate_kg` when the index is current, and how often a live checkout's index is behind when a box read starts.

## Directions, not tried

- Refresh the index incrementally before the read, as the `doc` reads do, instead of the full scan.
- Skip the graph in a read that prints nothing from it.
- Give the read paths a time budget in a test, on a repository of this size.

## To replay

The attached `box_speed_bench.py`, on a release build. Do not build in the main checkout: the installed binary is a link into its `target/release`.

## Now

Fixed by `fix(kg): a box read answers from an index that is behind, and loads the graph once` and the commit after it. Not installed yet.

A read copies an index that is behind into memory, without its chunks, and refreshes the copy; nothing is written on disk. One command loads the graph once.

Median wall seconds of 5 runs, release builds, this repository, `99589bf36` (before the graph) / the graph merge / fixed:

| verb | index current | one uncommitted edit behind |
|---|---|---|
| `box` | 1.71 / 3.08 / 1.78 | 1.70 / 21.43 / 1.95 |
| `box decisions` | 1.05 / 1.44 / 1.19 | 1.06 / 3.80 / 1.38 |
| `box find` | 0.40 / 1.22 / 0.69 | 0.39 / 2.61 / 0.75 |
| `knowledge/adr show` | 0.11 / 1.64 / 0.58 | 0.11 / 8.04 / 0.62 |
| `box check` | 0.14 / 1.61 / 0.42 | 0.15 / 9.68 / 0.48 |
| `quality check` | 0.62 / 7.16 / 0.93 | 0.66 / 18.84 / 0.90 |
| `quality/bugs check` | 0.21 / 1.09 / 0.53 | 0.20 / 2.49 / 0.53 |

`box` one edit behind was timed again (9 runs, old and fixed), because its first runs were disturbed: 3.08 there.

**What is left:** 0.2 to 0.5 s a call over the build before the graph, the cost of evaluating it. With no index at all a read still scans: 2.1 to 3.1 s, against 0.1 to 1.7 s.

**The answers** are those of a refreshed index. The scan that they replace differed from it for a document with merge conflicts, a path that `key-space.toml` excludes, a symlink, an `--assume-unchanged` file and committed classification rules.

## Closed

A read refreshes a copy of the index in memory and loads the graph once per command. The numbers are in Now; what is left is 0.2 to 0.5 s a call.
