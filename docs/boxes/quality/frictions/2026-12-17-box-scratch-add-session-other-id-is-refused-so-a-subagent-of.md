---
kind: entry
status: wontfix
title: box scratch add --session <other id> is refused, so a subagent of the same session tree cannot file into a named coordinator box
closed: 2026-12-20
created: 2026-12-17
entry_kind: friction
friction_kind: other
log:
- '2026-12-17 inbox created codescout:a1f7dd5b-60d4-43b5-8425-f35dd902929e'
- '2026-12-20 inbox -> wontfix codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: a1f7dd5b-60d4-43b5-8425-f35dd902929e
severity: low
status_since: 2026-12-20
tool: box
---

Not reproduced as titled, 2026-12-18 (installed binary): (1) `box scratch add --session <other id>` is refused on purpose: "`add` writes only the box of this session, and `--session` names another; drop --session" (src/cli/boxes/scratch.rs, help: `--session <id>  on any verb but add`). (2) A Claude Code subagent needs no `--session`: a haiku subagent of this session saw CLAUDE_CODE_SESSION_ID equal to the parent's plain id, and its plain `box scratch add` landed in the parent's box, listed beside the parent's entries. (3) A subagent id of the form <session>/<agent> (as usage.db stores it) is refused as a session id: "not one plain path component"; this was only seen with the id set by hand. So the friction is real only for a harness whose subagent has its own id. To reopen: file the harness and the value of the id variable inside the subagent.

## Closed

Not reproduced as titled (the entry says so). At HEAD a plain `scratch add` writes the session's own box; `--session X` answers 'NOT DONE: `add` writes only the box of this session ... drop --session' (src/cli/boxes/scratch.rs:251) and the id `<conv>/agent7` is refused as 'not one plain path component'; the error teaches the fix. Re-open for a harness whose subagent has its own id variable, with the harness and the id value.
