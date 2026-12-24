---
kind: entry
status: done
title: 'onboarding-refactor: two memories state a tool set that the live server does not advertise'
closed: 2026-12-24
created: 2026-12-01
entry_kind: friction
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Memory `research/setup-ab-fresh-onboarding-20261109` says a repository that was never onboarded lacks `references`, `call_graph` and `symbol_at`. I ran the installed binary (`cfdc0d911`) over MCP stdio in a fresh Rust repository with no `.codescout`. `tools/list` had 20 tools, and all three were there before `onboarding()`. Memory `architecture` says 21 tools and names `Library`; `Library` is not in the list I got, and this repository advertises 18.

**What I did:** used the live run, not the memories.

**Worth keeping:** a memory that states a count or a tool set needs the command that prints it, not the number.

## Closed

The work it describes has ended. The stale count is gone; the fresh-onboarding reference entry is dropped. (docs/boxes/memories/core/repo-architecture.md:45 (14 core tools))
