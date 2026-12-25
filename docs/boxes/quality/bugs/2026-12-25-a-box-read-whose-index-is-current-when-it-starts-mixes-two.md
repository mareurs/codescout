---
kind: entry
status: fixed
title: a box read whose index is current when it starts mixes two states of it when another process refreshes meanwhile
closed: 2026-12-25
created: 2026-12-25
entry_kind: bug
log:
- '2026-12-25 open created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
- '2026-12-25 open -> landed codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
- '2026-12-25 landed -> fixed codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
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

## Now

Fixed by 8279e9427 and 04479db8b, merged in d99256c1e, not in the installed build yet. The reads that write nothing go through `IndexReads` (`src/librarian/derived/index_reads.rs`): it compares the size and the time of the index and of its WAL before the open and after the read, and reads again after a change; after three tries the caller reads the documents.

**Measured 2026-12-25** with the attached script, on a throwaway clone:

| build | runs | paused | wrong |
|---|---|---|---|
| 4b84adbdf (before, release) | 120 | 72 | 12 |
| the branch (debug), pauses up to 4 s | 120 | 34 | 0 |
| the branch (debug), pauses up to 1.2 s | 200 | 173 | 0 |

The debug build held all of the fix but the last move of one function between two files.

**Also fixed:** the same mix with an active WAL, which this entry did not name; a test failed on it first.

**Not covered:** two parts of one graph can be of two states (`box check` asks for the incoming relations and then for the graph); each part is right. The readers through `open_fresh` are a bug of their own: [[2026-12-25-a-reader-through-open-fresh-runs-its-queries-with-no]].

**Verify after the next install:** the script gives 0 wrong, and `box knowledge/adr graph <entry> --json` is not slower than on 4b84adbdf. The speed of the fix was not measured.

## Closed

Verified on the installed build 0f203b22a, 2026-12-25, with the attached script on a throwaway clone: 200 runs, 171 paused, 0 wrong (4b84adbdf: 12 wrong of 72 paused).

The speed is the same: `box knowledge/adr graph <entry> --json`, 40 runs of each build in turn, median 500 ms on both.
