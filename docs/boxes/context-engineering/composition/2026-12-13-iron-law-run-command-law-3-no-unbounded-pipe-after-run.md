---
kind: entry
status: current
title: 'iron-law-run-command: law 3, no unbounded pipe after run_command'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-13-iron-law-run-command-law-3-no-unbounded-pipe-after-run/iron-law-run-command.md sha256:8e6282462929c2af92767997b7444ab6348c04c04236839bcd2d038e8a9c5aac
created: 2026-12-13
entry_kind: fragment
log:
- '2026-12-13 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-13 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
status_since: 2026-12-13
---

**Holds:** Law 3: never pipe unbounded run_command output; run it bare and query the @cmd_* buffer.

**Part of:** [[2026-12-13-every-mcp-client-reads-server-instructions-in-the-system]]

**Provides:** [[2026-12-13-the-prompt-forbids-an-unbounded-pipe-after-run-command]]

**Requires:** [[2026-12-13-iron-law-full-read-the-iron-laws-heading-and-law-1-no-full]]
