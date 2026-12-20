---
kind: entry
status: duplicate
title: codescout panics at shutdown (tokio-1.50.0 time/entry.rs:602 'A Tokio 1.x context was found, but it is being shutdown') and leaves an untracked .codescout/crash.log in the worktree, which a clean-worktree check then refuses
closed: 2026-12-20
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:10851a0e-62f1-4a07-a83b-ef219c206f21'
- '2026-12-20 inbox -> duplicate codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 10851a0e-62f1-4a07-a83b-ef219c206f21
severity: low
status_since: 2026-12-20
tool: mcp server shutdown
---

No detail given.

## Closed

Duplicate of [[2026-12-20-codescout-writes-a-panic-to-codescout-crash-log-at-process]] (friction, fixing) and of the bug [[2026-12-20-codescout-aborts-sigabrt-core-dump-when-a-thread-that]] (landed, fix 043bd240d). Same panic: tokio 1.50.0 time/entry.rs:602 at runtime shutdown. Read 2026-12-20/21 at the bytes of HEAD: the two sites of that bug are fixed (src/concept_search/attach.rs:395 and src/server.rs:1284, private current_thread runtimes) and the third site, src/librarian/tools/audit_doc_refs/resolver.rs, was merged as 6b8e6ecce (2026-12-21, an ancestor of HEAD, not gated, in no release). The untracked crash.log half does not arise in this repository: /.codescout/crash.log is in .gitignore.
