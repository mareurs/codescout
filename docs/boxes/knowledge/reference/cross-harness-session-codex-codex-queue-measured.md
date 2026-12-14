---
kind: entry
status: dropped
title: 'Cross-harness session: Codex: codex queue (MEASURED)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- `codex queue --thread <uuid|name> --message <text>` queued into an idle interactive session. The
  session started a turn at once and showed the text as a plain user prompt. No flag was needed.
- Codex gives no sign that the text came from another process. This differs from Claude Code, which
  labels peer messages.
- The Codex default sandbox blocked a post to the Claude socket (`PermissionError: [Errno 1]`).
  Codex asked to rerun the command outside the sandbox, and one approval fixed it. A real setup needs a
  configured permission for the socket.
- `codex queue` printed a warning about PATH aliases under a temp dir. The queue still worked.
- Thread id source in an isolated `CODEX_HOME`: table `threads` in `state_5.sqlite`.
- Codex async command hooks do not start a turn (DOCS, https://learn.chatgpt.com/docs/hooks): "If no
  turn is active, Codex waits until the next user turn." They are no `asyncRewake` equivalent.
- Not established: the `codex app-server` method bodies (`turn/start`, `thread/inject_items`), and the
  stability label of `queue`.
- `codex queue` has three outcomes (isolated `CODEX_HOME`, 2026-10-29): (1) attached TUI: a turn starts and
  shows; (2) thread loaded in the daemon with no TUI attached: a turn runs inside the daemon, unwatched
  (rollout 140,247 to 149,326 bytes, about 17,700 tokens); (3) thread not loaded: "Queued", exit 0, nothing
  runs; the message waits in `queue_1.sqlite` table `queued_items` (payload `UserInput`).
- A Codex session with codescout registered can post to a unix socket outside its workspace through
  codescout `run_command`: no block, no approval. The native Codex shell is blocked (`EPERM`).
- Live Codex shape on this machine: interactive `codex` processes hold no rollout file; the app-server
  daemon holds one per loaded thread; the interactive processes export no `CODEX_*` variable.

**Part of:** [[cross-harness-session-messaging-and-wake-paths-measured-2026]]

## Closed

Archived 2026-12-14 at the operator's word. Behaviour of Codex 0.165.0 measured on 2026-10-29; a third-party product, so the facts age with its version. docs/conventions/reaching-a-peer-session.md does not hold these measurements.
