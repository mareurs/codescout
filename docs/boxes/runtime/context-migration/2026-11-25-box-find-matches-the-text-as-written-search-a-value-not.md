---
kind: entry
status: dropped
title: 'box find matches the text as written: search a value, not Field: value'
closed: 2026-12-17
created: 2026-11-25
entry_kind: lesson
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (E7b-3 Task 2):** the entries of the box `claim-decay` hold their params fields as `**Field:** value` lines. A research note told the reader to run `codescout box claim-decay find "Automatable: yes"`. It found 0 entries, because the text is `**Automatable:** yes`, with the bold markers between the colon and the value. The note was wrong until the command was run.

**Rule:** a note that gives a `find` query is checked by running the query. Query the value (`find "measured-value-drift"`), which has no markup in it.

## Closed

Swept 2026-12-17. Obsolete: codescout box claim-decay find "Automatable: yes" returns 3 entries with the note that it searched for the entries that hold every word. The entry says 0.
