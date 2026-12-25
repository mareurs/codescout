---
kind: entry
status: open
title: a box read whose index is current when it starts mixes two states of it when another process refreshes meanwhile
created: 2026-12-25
entry_kind: bug
log:
- '2026-12-25 open created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
severity: low
status_since: 2026-12-25
---

A box read opens a current `derived.db` with `immutable=1`, so it takes no lock and sees no snapshot (`open_sqlite_readonly_no_sidefiles` in `src/librarian/derived/reader.rs`). When another process refreshes and checkpoints the index while the read goes on, tables read before and after come from two states. The exit code is 0, and the next read is right.

## Measured 2026-12-25

`knowledge/adr graph <entry> --json`, one document edited (title and one relation) and the index refreshed while the reader was paused (SIGSTOP) at a random moment. A right answer is all old or all new. Wrong: 9 of 80 on the branch `fix/kg-read-speed`, 1 of 80 on the build before it. The first wrong answer of each build was read: the new edge beside the old title. The two counts do not compare: the pauses were spread over 0.45 s and 1.2 s, and the slower build reads for longer.

Not measured: how often it occurs with no pause. It needs an edit and a whole refresh inside a read of about half a second.

## Direction, not tried

`steady_copy` in `src/librarian/derived/memory_copy.rs` closes the same window for an index that is behind: it compares the size and the time of the file before and after, and reads again on a change. The same check around the reads of `RepoGraph` (`src/librarian/kg/repo_graph.rs`) would close this one.

## To replay

The attached `torn_read_race.py`, on a throwaway clone.
