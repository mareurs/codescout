---
kind: entry
status: done
title: 'onboarding-refactor: a clean-repository run over MCP stdio found what reading and the suite did not'
closed: 2026-12-24
created: 2026-12-01
entry_kind: win
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Before any onboarding redesign I ran `codescout start` in a fresh repository with an empty HOME, over raw MCP stdio, and read what a client receives. Two wrong conclusions were avoided. The config the run wrote named `openai:text-embedding-3-small`, which the code reading alone did not show and which the suite does not catch ([[2026-12-01-onboarding-writes-a-hosted-embedding-model-nobody-chose]]). The same run disproved the memory that LSP tools wait for onboarding.

**Without it:** I would have kept the "recommended model" step as correct in the redesign, and I would have written onboarding into the rules as a prerequisite for the LSP tools.

**Worth keeping:** scout onboarding by running it in a clean repository, with HOME and the XDG paths replaced.

## Closed

The work it describes has ended. Onboarding redesign scout. (bug 2026-12-01-onboarding-writes-a-hosted-embedding-model... status fixed)
