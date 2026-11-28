---
kind: entry
status: open
title: 'A new friction or bug entry starts its own fix: a background session fixes it with TDD, passes the gate, commits to experiments and tells the sessions that depend on it'
created: 2026-11-28
entry_kind: idea
log:
- '2026-11-28 open created codescout:85849ee5-49fd-411c-9e5e-5a66a99a65a8'
source: operator, 2026-11-28
status_since: 2026-11-28
when: later
---

**Idea (operator, 2026-11-28).** A session that works on something else files a friction or a bug entry. Today a person must see it and start the fix. The idea: a system takes the new entry and fixes it without a person: tests first (TDD), then the fix, then `./scripts/gate.sh`, then a commit on `experiments`. Last, it posts a notice to the interested sessions: the fix is in, the build is done, they may restart the MCP server (`/mcp`).

**Seen on 2026-11-28.** A session on the hook-host design filed a friction in the `claude-plugins` recon box while it worked on something else. The entry named a gap (a grep zero taken as proof). Nobody owned the follow-up.

**Rests on:** [[2026-11-25-a-background-claude-code-session-runs-a-plan-in-a-named]]

**What exists today.**
- The trigger data: every friction, bug and recon entry is one file in a box, with `status: open` and a `created` date.
- `./scripts/gate.sh` is the done-condition; `./scripts/rb.sh` is the build.
- `post_notice` tells the other sessions of a repository.
- The idea of a background session that runs a plan in a named folder: [[2026-11-25-a-background-claude-code-session-runs-a-plan-in-a-named]].

**What is missing.**
- Something that notices a new entry (a hook, a poll or a box verb) and decides whether the entry is fixable without a person. Most frictions are about prompts or habits, not code.
- A session that owns a fix: an isolated worktree, not the shared checkout, because one index is shared and a peer's commit would sweep in staged work.
- A rule for the commit: the fix lands on `experiments` only after the gate passes; a red gate leaves the entry `open` with a note.
- The notice after the build: which sessions are interested, and the line that says the build is done and `/mcp` is enough.

**What it costs.** Simplicity: one more automatic actor next to the person. Few turns: a person saves turns on the fix, but must still review. Unattended commits on a shared branch are the main risk.

**What would show it wrong.** A fix that passes its own new test and the gate but does not remove the friction; the rate of reverted auto-commits; entries that were fixable only by a decision of the operator.

**Order.** (1) The background session of the entry above. (2) Start by hand on one entry class (a bug with a reproducing command), with a person approving the commit. (3) Only then the trigger and the notice.

**Open.** Which entry kinds qualify; whether a person approves each commit at first; who owns the process (a codescout command, a companion hook or `claude -p`).
