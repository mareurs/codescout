---
kind: entry
status: inbox
title: A task delegated over session-bridge and later started locally runs twice because neither session claims the bug entry or broadcasts start
created: 2026-12-30
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-30 inbox created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-30
tool: session-bridge / box
---

**What happened (2026-12-30):** Session A (`01f58610`) sent a `session-bridge` notice on 2026-12-29 asking Session B (`9bb52739`) to implement `quality/bugs/2026-12-29-a-declared-workspace-member-whose-id-differs-from-its` on a new branch once a prerequisite branch merged (`"the implementation is not started"`). Next morning, Session B dispatched a worktree session (`23ebf271`) at `07:41 UTC` for that bug, while Session A was resumed directly on a new branch (`declared-member-one-name`, commits `08:11–08:29 UTC`) and implemented the same ~650-line change + Opus review in parallel. Neither session set `claimed_by` on the bug entry nor sent a repository `post_notice` when starting implementation.

**Why it matters:** Two full Opus implementation + review cycles paid for the same fix, discovered only right before merge.

**Possible fixes:**
1. Teach/enforce setting `--claimed_by <session>` on a `quality/bugs` entry (or broadcasting a start `post_notice` naming the bug key and files) whenever a session starts implementing an open bug, especially one previously discussed across sessions.
2. Warn on `box` / `edit_file` when another live session recently cited or claimed the same open bug key.
