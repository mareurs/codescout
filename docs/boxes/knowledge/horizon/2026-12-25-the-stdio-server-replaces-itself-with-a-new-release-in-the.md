---
kind: entry
status: open
title: The stdio server replaces itself with a new release in the same process, so no session needs /mcp after a rebuild
created: 2026-12-25
entry_kind: idea
log:
- '2026-12-25 open created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
status_since: 2026-12-25
---

**Why:** after each release build every open session needs a person to type `/mcp`. In 14 days one operator typed about 55 messages that say only "reconnected".

**Shown to work (2026-12-25, Claude Code 2.1.358):** the attached probe, a small stdio MCP server, answers a call and then runs `execv` on itself. The pid, the parent and both pipes stay. The new image does not wait for `initialize`; it sends `notifications/tools/list_changed`. The client read `tools/list` again, called the changed tool and a tool that only the new image has. Same result with `claude -p` and in an interactive session.

**Not shown:** the same with this server (rmcp has `serve_directly`, which skips the handshake); whether a client reads new server `instructions` before the next session; other clients (Codex, Pi, agy).

**What the swap must hold:**
- only between requests: none in flight, no byte of a next one read from stdin, the last reply written;
- not while a background job of this session runs; `@cmd_*` and `@tool_*` buffers are lost, as at `/mcp`;
- the new binary first answers a real `initialize` and `tools/list` as a child process. If it does not, the old image stays: a failed `execv` target would leave the session with no server, and an interactive client does not restart one;
- only for a build that the release script marked as installed, not for each `cargo build`;
- the client's `initialize` params go over to the new image.

**Other ways:** a launcher process that keeps the pipes and restarts a child (it also survives a crash, but adds a process per session and the parent pid no longer names the client); typing `/mcp` into terminals that a tool owns (only those terminals, and only at an empty prompt).
