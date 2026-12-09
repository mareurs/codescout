---
kind: entry
status: open
title: 'T-29: Two OVERLAPPING `read_file` ranges, stitched as if continuous'
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-29
**Tool:** read_file
**Verdict:** wrong-tool
**Summary:** Read scripts/build-windows.sh as (1-45) and then (45-62) and treated the two results as one continuous read. Line 45 came back in both, so the stitched text held a duplicated # line that exists nowhere in the file, and the edit_file anchor built from it failed with 'old_string not found'. Worth an entry because the failure surfaces one layer away from its cause, wearing the costume of a different bug: 'old_string not found' is exactly what a stale or concurrently modified file looks like, and a peer session was in fact writing to this repo at the time, so the wrong diagnosis was not merely available, it was plausible. What prevented it was edit_file printing the real bytes in its error, which made the non-existent duplicate line obvious in one round-trip. Ideal: one call spanning the range, or grep for the anchor to get its exact bytes; if two calls are genuinely needed make the ranges disjoint (1-44, 45-62) — an off-by-one in the join between two reads is invisible, whereas an off-by-one inside a single range is not.
**Prompt gap:** read_file's contract is per-call and says nothing about composing calls, so nothing warns that overlapping ranges duplicate their shared lines. Same family as [[bug-fix-session-log:W-63]] — a reconstruction of what a tool returned, mistaken for what the artifact contains.
**Observed:** Read scripts/build-windows.sh as (1-45) then (45-62) and mentally concatenated them. Line 45 appeared in BOTH results, so the stitched text contained a duplicated `#` line that exists nowhere in the file. The edit_file anchor built from it failed with `old_string not found`, which reads like a stale file rather than a bad read. The tool then printed the real bytes in its error, which is the only reason it was caught in one round-trip instead of sending me looking for a concurrent writer.
**Ideal:** One call covering the whole span, or `grep` for the anchor to get its exact bytes. If two calls are genuinely needed, make the ranges disjoint (1-44, 45-62) — an off-by-one in the JOIN is invisible, whereas an off-by-one inside a single range is not.
**Status:** open
**Severity:** low
**Refs:** [[bug-fix-session-log:W-63]]

### T-29 — Two OVERLAPPING `read_file` ranges, stitched as if continuous

**Tool:** `read_file(path, start_line, end_line)` × 2 — **verdict: wrong-tool**

Read `scripts/build-windows.sh` as `(1-45)` and then `(45-62)`, and treated the two
results as one continuous read. Line 45 came back in **both**, so the stitched text held a
duplicated `#` line that exists nowhere in the file. The `edit_file` anchor built from it
failed with `old_string not found`.

**Why it is worth an entry:** the failure surfaces one layer away from its cause, wearing
the costume of a different bug. `old_string not found` is exactly what a *stale* or
*concurrently modified* file looks like — and a peer session was in fact writing to this
repo at the time, so the wrong diagnosis was not merely available, it was plausible. What
prevented it was `edit_file` printing the real bytes in its error, which made the
non-existent duplicate line obvious in one round-trip.

**Ideal:** one call spanning the range, or `grep` for the anchor to get its exact bytes. If
two calls are genuinely needed, make the ranges **disjoint** (`1-44`, `45-62`) — an
off-by-one in the join between two reads is invisible, whereas an off-by-one inside a
single range is not.

**Prompt gap:** `read_file`'s contract is per-call and says nothing about composing calls,
so nothing warns that overlapping ranges duplicate their shared lines. This is the same
family as `bug-fix-session-log:W-63` — a reconstruction of what a tool returned, mistaken
for what the artifact contains.
