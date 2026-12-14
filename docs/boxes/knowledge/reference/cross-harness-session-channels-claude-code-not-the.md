---
kind: entry
status: dropped
title: 'Cross-harness session: Channels (Claude Code) — not the recommended path'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- `capabilities.experimental['claude/channel']` plus `notifications/claude/channel` (DOCS,
  `channels-reference.md`). Research preview; custom channels need
  `--dangerously-load-development-channels server:<name>`; the flag is ignored under `-p`; Claude Code
  drops events silently when the channel is not registered.
- Workers found conflicting reports on whether a channel event wakes an idle session
  (https://github.com/anthropics/claude-code/issues/44380 says it does not for chat plugins).
- codescout pins `rmcp` 1.3.0. Its capability type is `BTreeMap<String, JsonObject>` and it has
  `CustomNotification::new(method, params)`, so codescout can probably declare and send a channel
  notification. Not compiled. `get_info` (src/server.rs:2774) declares tools, tool_list_changed and resources, plus the unix-only experimental `codescout/nativeExecutionFence`; it declares no `claude/channel` capability.
- The socket is documented, needs no flag, and was measured. Prefer it.

**Part of:** [[cross-harness-session-messaging-and-wake-paths-measured-2026]]

## Closed

Archived 2026-12-14 at the operator's word. A part of the cross-harness messaging study of 2026-10-29 (Claude Code 2.1.284 to 2.1.311, Codex 0.165.0), whose parent entry is archived. The skill that came from it is shipped (claude-plugins:a4df207; docs/conventions/reaching-a-peer-session.md, line 53). Claude Code is now 2.1.346, so a measured detail may have changed.
