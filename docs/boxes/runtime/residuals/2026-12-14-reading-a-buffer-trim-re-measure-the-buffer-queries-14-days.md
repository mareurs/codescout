---
kind: entry
status: done
title: 'Reading a buffer trim: re-measure the buffer queries 14 days after a binary with the trimmed text runs'
closed: 2026-12-28
created: 2026-12-14
entry_kind: measurement
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-28 open -> blocked codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
- '2026-12-28 blocked -> done codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
status_since: 2026-12-28
---

**Start:** the day a binary built from `7a3f329dc` or later serves sessions of this repository. The guide text is compiled in, so a merge alone starts nothing; `rb.sh` is on hold (see the `native-delivery` notice of 2026-12-14). **Due:** 14 days after that day.

**What changed:** the five fragments of `## Reading a buffer` went from 2,194 B to 1,258 B (about 936 B less per delivery; one delivery measured 2,411 B before, so about 1,475 B after). Commits `22bf5b14f` (text) and `22b14a2dd` (anchors). The envelope fields in prose, the `$.foo` and line-range examples, the guess the `hint` makes and the clipped-line sentence are gone: the response says each of them where it is needed (`hint` field, Iron Law 3, `read_file`'s own `grep -o` route).

**Baseline (2026-12-14, 7 days, 23 sessions, 274 buffer queries):** 160 line ranges, about 71 shell commands on a handle, 8 `jq`, 18 `json_path` on `@tool` (8 `.key`, 8 `[N]`, 2 one `[*]`), 0 nested `[*]`, 0 negative index, 0 `["key"]`, 0 filter or slice; 5 errors, 1.8%, none about the path grammar.

**Measure:** `python3 scripts/probe_buffer_query_use.py 14`, on the sessions after the start day (the script reads every transcript of the window, so cut by hand at the start day or run it with the days since that day).

**Prediction:** (a) a delivery of the section is under 1,600 B; read one delivery in a transcript. (b) The share of buffer queries that end in an error stays under 4%, with at least 150 queries; below that, extend the window. (c) At most 1 `json_path` call with a filter or a slice (`UNSUPPORTED(filter/slice)` in the script's labels).

**Rule:** if (b) or (c) breaks, `git revert 22bf5b14f` and reaffirm the four fragments. A call is not a need, and there is no control group: a model that does not know `[-N:]` does not try it, so a quiet result is not proof that the grammar line was useless; it only shows that the trim cost no visible errors.

**Close:** `done` with the numbers; `dropped` with a reason if the section changed again before the date.

## Closed

Measured 2026-12-28 over the 14 days since the trimmed text was first served; all three predictions hold.
(a) One delivery of the section is 1,476 B (limit 1,600), read in the transcripts: 792 deliveries of that size, the last on 2026-12-28. The earlier text was 2,412 to 2,451 B.
(b) 293 buffer queries in 35 sessions that got the section first, 1 error (0.34%, limit 4%, sample floor 150). The error is an expired `@file_` handle, not the path grammar.
(c) 0 `json_path` calls with a filter or a slice (limit 1).
The trim stays; no revert. Command: `python3 scripts/probe_buffer_query_use.py 14`. The size came from the text between the section's start and end markers in the tool results.
