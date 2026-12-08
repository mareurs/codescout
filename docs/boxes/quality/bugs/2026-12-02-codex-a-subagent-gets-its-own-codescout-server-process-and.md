---
kind: entry
status: open
title: 'Codex: a subagent gets its own codescout server process and does not start on the project its parent activated (suspected)'
anchors:
- src/tools/invocation_context.rs#codex_fields sha256:b50e80a393a7796c0fa6f3641af7504f1edd1f2f6037fee9686bdfb1d5b3049b
created: 2026-12-02
entry_kind: bug
log:
- '2026-12-02 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: medium
status_since: 2026-12-02
---

**Measured (2026-12-02, codex-cli 0.172.0, one run).** A probe MCP server logged a parent call and a call from one spawned subagent. The two calls reached two server processes, each with its own `initialize`. `_meta.sessionId` was the same; the subagent's `_meta.threadId` differed, and `x-codex-turn-metadata` held `thread_source: "subagent"`, `subagent_kind: "thread_spawn"`, `parent_thread_id`.

**Suspected, not reproduced.** A server process holds its own active project. So after the parent's `workspace(action="activate")` on a worktree or another repository, the subagent's unpinned call likely resolves to the process's starting project, and a write lands there. Not measured: the cwd of the subagent's process, and whether it replays anything of the parent's activation.

**Reproduce:** in a Codex session, activate a second checkout, spawn a subagent, have it call `workspace(action="status")` with no `workspace=`, and compare the project root with the parent's.

**Fix direction:** `_meta` carries `parent_thread_id`; the two processes could share the activated root through the per-user state directory. See `docs/superpowers/specs/2026-12-02-subagent-workspace-design.md`, which leaves Codex out of its first version.

**Workaround:** brief a Codex subagent with `workspace=<abs path>` on each call.
