---
kind: entry
status: done
title: The migrating-trackers skill has no command to list the remaining flat trackers
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened:** Step 1 of the `migrating-trackers` skill says to list the flat trackers with record counts and with what reads or writes them. It names no command for this. `codescout trackers inventory` takes one source path, and `codescout trackers --help` shows no list verb. In `docs/trackers/` I used `ls`, `wc -l` and a `grep -c` regex that I wrote myself. The regex counted 0 records in 16 of 47 flat files, so its counts are not a reliable basis for choosing a tracker.

**What the user said:** "hai sa facem migrarea la ultimele trackere legacy". The user did not name the trackers, and no file or memory I read lists which ones remain.

**Cost:** 4 calls before the first proposal, and the result is a guess. The writer-list check of Step 0 is also manual: I grepped the companion plugin by hand. `patterns-tracker.md` of the reconnaissance skill still names `docs/trackers/reconnaissance-patterns.md`, so that writer entry is accurate today.

**Wanted:** One call that lists each flat tracker with its record count (from the same parser as `inventory`), its readers and its writers. Or a `--all` form of `inventory` that prints one summary line per source.

## Closed

Swept 2026-12-17. Fixed in 7b3eb6bc (claude-plugins): box-layout layout_inventory.py lists the trackers, and the skill Step 0.5 uses the plan.
