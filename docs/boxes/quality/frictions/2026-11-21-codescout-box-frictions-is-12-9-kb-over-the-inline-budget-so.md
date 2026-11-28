---
kind: entry
status: fixed-verified
title: '`codescout box frictions` is 12.9 KB, over the inline budget, so its Statuses and Verbs sections stay in the buffer'
closed: 2026-11-28
created: 2026-11-21
entry_kind: friction
friction_kind: discoverability
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: low
status_since: 2026-11-28
tool: box
---

**Observed 2026-11-21, session 150acfa9 (surface audit).**

**Call:** `run_command("codescout box frictions")`, the documented first step before work in a box.

**Result:** `--- stdout: 1907 of 12922 bytes shown; all of it: output_id ---`. The inline part held the start of the readme (the admission rules, cut in the middle of a bullet) and the end (the last 3 hot entries and the 4 verb lines). The sections `## Vocabularies`, `## Rules for entries`, `## Statuses` and `## Verbs` were not shown. Those four sections are what a writer needs.

**Recovery:** 1 call. `read_file("@cmd_…", start_line=8, end_line=90)`.

**Which admission rule:** the call succeeded but the output was truncated at the part that teaches the use.

**Size, by reading the buffer:** `## First mining pass — 2026-11-11` and `## Healthy — not frictions` are history and reference. They are a large part of the 142 lines. The same call on `work-streams` printed whole, because that readme is short.

**Wanted, one of:** (a) the box prints the verbs and the hot view before the readme, so the head of the output is the part that acts; (b) the frictions readme moves the mining-pass record and the healthy table to a linked file; (c) `codescout box <key>` prints a heading map when the readme is over the budget, as `read_file` does for markdown.

**Not measured:** the readme sizes of the other 5 collections. `work-streams` fits; the others were not opened in this session.

## Closed

The frictions readme shrank from the 12.9 KB the entry saw to 2,702 bytes (commit 42e8aa7b7). `codescout box frictions` now prints 5,673 bytes in full, with Statuses and Verbs visible inline.
