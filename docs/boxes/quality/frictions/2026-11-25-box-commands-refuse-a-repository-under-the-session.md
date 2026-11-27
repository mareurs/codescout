---
kind: entry
status: wontfix
title: 'box commands refuse a repository under the session scratchpad: the system temp dir guard'
closed: 2026-11-27
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-27 inbox -> wontfix codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-27
tool: codescout box new
---

A clone of claude-plugins in the session scratchpad (the folder under the cc-tmp cache that the session names for temporary files) made box new refuse: 'refusing to write an artifact rooted under the system temp dir into the shared persistent catalog'. The session is told to put temporary files in that scratchpad, so an experiment repository there cannot use box verbs. Moving the clone to a folder under ~/work/claude fixed it. The text could say which places are accepted.

## Closed

Does not reproduce any more on a box verb, and the old path is not a goal.

Two live runs this session with a throwaway catalog outside the temp dir (TMPDIR=/home/marius/.cache/cc-tmp, the repo under its scratchpad): with the `/.codescout/derived.db*` line committed, `codescout box new issues bugs/bugs --title Bugs` made the box and exited 0. Without the line it was refused with the opt-in message (`NOT DONE — this checkout has not opted in to the derived index ... commit the line`), never with the temp-dir message. The temp guard (`guard_temp_workspace_write`) is now called only from `ensure_old_row` (`src/librarian/tools/old_row.rs`) and `reindex.rs`, the old-catalog path; a box write on an opted-in checkout goes through the derived index. The ADR `2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone` says compatibility with the old catalog is not a goal.

Limits: the guard text still does not list the accepted places. Its hint names `CODESCOUT_ALLOW_TEMP_WORKSPACE=1` and an isolated catalog. A legacy `doc` write into the shared catalog from a temp-rooted repo is still refused, by design. The runs used the PATH binary 0.15.0, which may be older than HEAD; the call sites were read in the HEAD source.
