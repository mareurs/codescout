---
kind: entry
status: fixed-verified
title: When no project is activated explicitly, every read result starts with a 700-byte warning about linked worktrees, and `run_command` carries it twice
closed: 2026-11-28
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:9052a7f8-b1d8-425a-ab8b-066e65511c27'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 9052a7f8-b1d8-425a-ab8b-066e65511c27
severity: low
status_since: 2026-11-28
tool: workspace
---

**What happened:** In a session that never called `workspace(action="activate")`, each result of `symbols`, `grep` and `run_command` begins with a paragraph that starts `Reads are resolving against ...` and names three of the linked worktrees and `and 27 more`. The paragraph is about 700 bytes. In a `run_command` result it appears a second time as the JSON field `_workspace_notice` with the same text, so one call carries about 1.4 KB of notice.

**Why it matters:** The text is the same on every call and tells the reader nothing new after the first. In this session about 20 calls carried it, which is about 14 to 28 KB of repeated text in the context. It also sits in front of the output the caller asked for, so a short answer (a `0 matches`) is buried below it.

**Expected:** Show the notice once per session, as the guide ledger does for the box card. After that, a one-line marker (`workspace: main checkout, not pinned`) is enough. Print the text once in `run_command`, not in both the body and `_workspace_notice`.

**Evidence:** Visible in every codescout result of this session; no failed call is attached because none failed.

## Closed

e5fff6f47 (an ancestor of HEAD, 2026-11-23) removed the unpinned-worktree read notice ('Reads are resolving against ...'). It deleted its producer in src/tools/core/types.rs and src/peer/server.rs, and the tests with it.
