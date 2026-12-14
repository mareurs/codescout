---
kind: entry
status: dropped
title: 'Cross-harness session: Claude Code: inbox socket (MEASURED)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- Each session binds `/run/user/<uid>/cc-socks/<pid>.sock`. The path is in the env var
  `CLAUDE_CODE_MESSAGING_SOCKET` (plain path, no `uds:` prefix), with `CLAUDE_CODE_MESSAGING_TOKEN`.
  The codescout MCP child process holds both variables.
- Wire format: one JSON line per message, ended by a newline. Captured from a real `SendMessage`:
  `{"msgV":1,"msg_id":"<uuid>","type":"user","message":{"role":"user","content":"<cross-session-message from=\"uds:...\" from-name=\"...\" from-mode=\"prompting\">\n...\n</cross-session-message>"},"priority":"next","from":"uds:/run/user/<uid>/cc-socks/<pid>.sock"}`
  Socket credentials (`SO_PEERCRED`) carried the sender pid.
- The server sends no reply bytes.
- `SendMessage(to="uds:<path>")` works in 2.1.312 although the tool text says names only.
- Posts that were delivered to the same session: descendant with auth line, descendant without,
  detached (`setsid -f`) with and without the auth line.
- A post from a Codex process (not a descendant, no auth line, `from="codex-xtalk"`, not a `uds:`
  address) woke an idle Claude session. The TUI showed `Message from @codex-xtalk`.
- Docs: `https://code.claude.com/docs/en/cross-session-messaging.md`. Inbound control is
  `crossSessionInbound` = accept / hold / refuse. The default depends on the permission mode of both
  sessions. Cap about one million characters; at most 50 queued; loop throttling.
- Not measured: `hold` with a sender that claims `from-mode="bypassing"`; whether `from-mode` is
  verified; cross-user; delivery while the receiver is idle without a TUI.
- Security: any process under the same OS user can post with any `from` and `from-name`. The receiver
  treats the text as a peer message, never as user input or approval.

**Part of:** [[cross-harness-session-messaging-and-wake-paths-measured-2026]]

## Closed

Archived 2026-12-14 at the operator's word. A part of the cross-harness messaging study of 2026-10-29 (Claude Code 2.1.284 to 2.1.311, Codex 0.165.0), whose parent entry is archived. The skill that came from it is shipped (claude-plugins:a4df207; docs/conventions/reaching-a-peer-session.md, line 53). Claude Code is now 2.1.346, so a measured detail may have changed.
