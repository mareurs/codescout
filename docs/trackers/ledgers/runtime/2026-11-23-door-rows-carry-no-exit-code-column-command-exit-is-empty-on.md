---
kind: entry
status: open
title: 'Door rows carry no exit code column: command_exit is empty on every call:box and call:py row'
created: 2026-11-23
entry_kind: note
log:
- '2026-11-23 open created codescout:ab5874e5-66de-42da-9a88-16ee3bebe252'
status_since: 2026-11-23
topics:
- door-rows
---

**Decision for the operator.** Record the exit code of a door call in `command_exit` (and `command_timed_out` for a timeout), as the MCP `run_command` rows do.

**Today.** `friction-probe.py --rows door` reads the exit code from the stored text, `exit code N: ...`, in `door_class()`. Measured 2026-11-23 on `.codescout/usage.db`, `call:box` rows since 2026-11-21: 1,307 rows, `command_exit` empty on all of them. The class split (refusal = exit 2, failure = other) is exact only while that text prefix stays the way it is.

**What a column adds.** A SQL count of refusals and failures without the text (the probe and `box frictions recent` both parse it today), and a class that survives a change of the message format.

**Cost.** Rust in the door recorder, a column that already exists, no migration. Old rows stay empty, so the probe keeps its text reader for them.
