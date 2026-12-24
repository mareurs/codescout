---
kind: entry
status: done
title: 'subagent-workspace: the server gets no agent identity in auto mode'
closed: 2026-12-24
created: 2026-12-02
entry_kind: friction
log:
- '2026-12-02 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the horizon idea `2026-12-01-a-subagent-has-a-workspace-of-its-own-...` says "The server already receives the caller" through `principal-stamp.mjs`. The hook core stamps nothing when `permission_mode` is `auto` (`claude-plugins:codescout-companion/hooks/core/edit-guards.mjs`, `principalStampInput`), and the operator's `~/.claude/settings.json` sets `defaultMode: auto`. In `.codescout/usage.db`, `agent_id` is non-null on 3678 of 9429 rows on 2026-11-17 and on 0 rows of every day from 2026-11-18 to 2026-12-02. Reprint: `select date(called_at), count(*), sum(agent_id is not null) from tool_calls group by 1`.

**What I did:** stopped before designing on the stamp; proposed an identity channel that does not rewrite the tool input.

**Worth keeping:** an ADR amendment that removes a signal also removes it from every later idea built on it; count the signal in usage.db before designing on it.

## Closed

The work it describes has ended. Design went on; the gap is written where the stamp is. (~/work/claude/claude-plugins/codescout-companion/hooks/core/edit-guards.mjs:524 documents the auto-mode gap; horizon 2026-12-01 subagent workspace adopted)
