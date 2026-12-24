---
kind: entry
status: open
title: 'knowledge graph merge: box reads are 2 to 60 times slower, because each falls back to parsing every Markdown file when the derived index is one edit behind'
created: 2026-12-24
entry_kind: bug
log:
- '2026-12-24 open created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
severity: high
status_since: 2026-12-24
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
