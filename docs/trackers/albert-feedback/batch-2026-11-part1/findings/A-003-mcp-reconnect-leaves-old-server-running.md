# A-003 — `/mcp` reconnect left the replaced server running (still reproduces)

- **Kind:** bug (harness side)
- **Severity:** low
- **Surface:** Claude Code `/mcp` reconnect; codescout stdio server
- **Date:** 2026-11-16
- **Build:** afac1bb72 (new server); the left-over one was the previous daily build

**Did:** in a live session, changed the project's MCP config to the experimental launcher, then
typed `/mcp` and reconnected codescout.

**Expected:** the old server process exits once the new one is connected.

**Got:** both servers are children of the same `claude` process. The old one was still alive
12+ minutes after the reconnect, with its stdin and stdout still sockets and no child
processes. The new server answered normally (`workspace(status)` → `git_sha: afac1bb72`).

**Repro:** 1/1 on Claude Code 2.1.325. Not yet re-checked over a longer window or a second
reconnect.

**Evidence:** `ps` and `/proc/<pid>/fd` listings kept locally in `raw/`.

**Cost:** none for the work itself; one idle server's memory, and some confusion about which
server the session uses.

**Known?** Yes: `docs/issues/archive/2026-09-25-mcp-reconnect-can-leave-the-replaced-server-connected.md`
(status mitigated; the leak is attributed to the harness, the upstream report not filed). This adds
a data point: still happens on Claude Code 2.1.325 (that file measured 2.1.282).

**Idea:** file the drafted upstream report; the version range now spans 2.1.282 to 2.1.325.
