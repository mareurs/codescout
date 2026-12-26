---
kind: entry
status: adopted
title: The stdio server replaces itself with a new release in the same process, so no session needs /mcp after a rebuild
closed: 2026-12-26
created: 2026-12-25
entry_kind: idea
log:
- '2026-12-25 open created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-25 open -> exploring codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-26 exploring -> adopted codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
status_since: 2026-12-26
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

**Better, tried the same day:** a launcher process that keeps the pipes and starts the new server before it stops the old one (`launch.py`, with the installed codescout): 1,000 requests across 3 swaps, 1,000 answers, none twice (`stress.py`); the new child answered `initialize` after about 0.1 s. `execv` can not go back when the new image dies. Design: `docs/superpowers/specs/2026-12-25-server-swaps-itself-design.md`.

**Another way:** typing `/mcp` into terminals that a tool owns (only those terminals, and only at an empty prompt).

## Closed

Built in the launcher form (not `execv` in place), merged as d36ec7fd5 and installed on 2026-12-26. What stays open: 2026-12-26-a-session-that-works-in-another-active-project-takes-a-new, and the two launcher entries of 2026-12-26 in runtime/residuals.
