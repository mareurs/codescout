---
kind: entry
status: done
title: trackers check reports earlier entries that a second tracker's apply touched in an existing collection
closed: 2026-12-17
created: 2026-11-28
entry_kind: friction
log:
- '2026-11-28 open created codescout:9d8e9cfc-218b-433f-bfe5-3d547c06d7c4'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Seen:** 2026-11-28, moving the second Pika tracker (`codescout-usage-hookify`, 16 records) into the collection `codescout/pika` that already held the first tracker's 29 entries (`codescout-usage-frictions`, committed).

**What happened:** `apply` rewrote the citations `[[codescout-usage-hookify:H-N]]` to `[[codescout-pika:H-N]]` inside 3 of the first tracker's entries ([[2026-05-23-iron-law-slips-persist-under-deny-mode-session-2026-05-23-4:U-18]], [[2026-11-08-il3-pipe-to-trimmer-followed-by-newline-310-refusals-in-14:U-53]], [[2026-11-08-il3-shell-on-source-files-sed-n-awk-through-run-command-220:U-54]]). That is correct. `check` then counted those 3 files as changed entries and reported each one as "has the token U-N in its first heading, and no source record has it", so the run was not clean. The 4 files of the box's `scripts/` folder were reported too (known, see the scripts-folder entry).

**Why it matters:** the second tracker of a pair that cite each other always trips it, and the report reads like data loss when it is not.

**Do now:** read the 3 files' diff (`git diff -U0`): only citation lines changed. Treat the 3 lines as known, say so in the review, commit.

**Fix wanted in core:** `check` should skip a file in the collection whose entry key is not in the plan when the only change `apply` made is a citation rewrite.

## Closed

Swept 2026-12-17. Fixed in d17625de5 (same_entry).
