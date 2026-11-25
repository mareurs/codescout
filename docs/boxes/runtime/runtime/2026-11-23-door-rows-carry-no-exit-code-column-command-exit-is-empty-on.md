---
kind: entry
status: done
title: 'Door rows carry no exit code column: command_exit is empty on every call:box and call:py row'
closed: 2026-11-23
created: 2026-11-23
entry_kind: note
log:
- '2026-11-23 open created codescout:ab5874e5-66de-42da-9a88-16ee3bebe252'
- '2026-11-23 open -> done codescout:ab5874e5-66de-42da-9a88-16ee3bebe252'
status_since: 2026-11-23
topics:
- door-rows
---

**Decision for the operator.** Record the exit code of a door call in `command_exit` (and `command_timed_out` for a timeout), as the MCP `run_command` rows do.

**Today.** `friction-probe.py --rows door` reads the exit code from the stored text, `exit code N: ...`, in `door_class()`. Measured 2026-11-23 on `.codescout/usage.db`, `call:box` rows since 2026-11-21: 1,307 rows, `command_exit` empty on all of them. The class split (refusal = exit 2, failure = other) is exact only while that text prefix stays the way it is.

**What a column adds.** A SQL count of refusals and failures without the text (the probe and `box frictions recent` both parse it today), and a class that survives a change of the message format.

**Cost.** Rust in the door recorder, a column that already exists, no migration. Old rows stay empty, so the probe keeps its text reader for them.

## Closed

Done in fd85f5206 (patch-id 227b441387e10ebd): a door row of codescout box and codescout py stores its process exit in command_exit (0 for a success, the run number for an error; NULL for a codescout call error). The probe reads the class from it in 9572e99f8, and keeps the text rule for rows of older builds. Live check 2026-11-23: call:box, error, exit 2, client door.
