---
kind: entry
status: open
title: 'BL-81: reproduce the Codex subagent that starts its own server on the wrong project'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 2. **Bug:** [[2026-12-02-codex-a-subagent-gets-its-own-codescout-server-process-and]]

**Next:** Reproduce with the entry's recipe in Codex; then share the activated root through `parent_thread_id` (spec 2026-12-02-subagent-workspace-design).

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: git grep for parent_thread_id and thread_spawn in src at experiments finds nothing; the stale-root effect was never reproduced.

## Now

2026-12-24: reproduced, twice; the evidence is in the bug's Now. Left: the fix, in two places that must land together: the server gives a thread with a `parent_thread_id` its parent's activated root, and the companion's subagent bootstrap text stops telling a Codex subagent to activate the session's folder.
