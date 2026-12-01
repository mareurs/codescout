---
kind: entry
status: known
title: /mcp reconnect left the replaced server running (still reproduces on Claude Code 2.1.325)
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
severity: low
status_since: 2026-11-17
surface: Claude Code /mcp reconnect, codescout stdio server
---

Source: Albert's batch `albert-feedback-2026-11-part1`, finding A-003, reported 2026-11-16. The fault is on the harness side. The new server was build `afac1bb72`; the left-over one was the previous daily build.

**Did:** In a live session, changed the project's MCP config to the experimental launcher, then typed `/mcp` and reconnected codescout.

**Expected:** The old server process exits once the new one is connected.

**Got:** Both servers are children of the same `claude` process. The old one was still alive 12+ minutes after the reconnect, with its stdin and stdout still sockets and no child processes. The new server answered normally (`workspace(status)` returned `git_sha: afac1bb72`).

**Repro:** 1/1 on Claude Code 2.1.325. Not re-checked over a longer window or with a second reconnect.

**Evidence:** Albert kept `ps` and `/proc/<pid>/fd` listings locally (not filed).

**Cost:** None for the work itself: one idle server's memory, and some confusion about which server the session uses.

**Known?** Yes: `docs/issues/archive/2026-09-25-mcp-reconnect-can-leave-the-replaced-server-connected.md` (status mitigated; the leak is attributed to the harness; the upstream report is not filed). This entry adds a data point: it still happens on Claude Code 2.1.325, while that file measured 2.1.282. The data point is recorded in that file's Evidence section (2026-11-16).

**Idea:** File the drafted upstream report. The version range now spans 2.1.282 to 2.1.325.
