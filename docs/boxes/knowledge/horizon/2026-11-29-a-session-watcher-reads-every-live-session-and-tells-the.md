---
kind: entry
status: adopted
title: A session watcher reads every live session and tells the operator only what needs a person
closed: 2026-12-28
created: 2026-11-29
entry_kind: idea
log:
- '2026-11-29 open created codescout:d81e4594-6bf9-4133-a41a-9db16f08af9f'
- '2026-11-29 edited:when codescout:d81e4594-6bf9-4133-a41a-9db16f08af9f'
- '2026-11-29 open -> exploring codescout:d81e4594-6bf9-4133-a41a-9db16f08af9f'
- '2026-12-28 exploring -> adopted codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
source: 'operator, 2026-11-29: an orchestrator that watches all sessions'
status_since: 2026-12-28
when: next
---

**Valid:** dated 2026-11-29

**Work moved (2026-11-29):** the operator widened this idea into the external consumer: a web front with Claude Code behind it that watches, answers and gates every session. Its design, decisions and progress live in the box `consumer` of the repository `../consumer` (`codescout box --project ../consumer external consumer`); design entry `2026-11-29-consumer-one-web-front-with-claude-code-behind-it-that`. This watcher is its piece 4.

**Scope note:** this ledger holds the box and ledger system. The watcher reads session-bridge (claude-plugins) and git state, and it reports through boxes. Promote the session-bridge part to claude-plugins when it becomes a spec.

This idea is the sensor half of [[2026-11-29-a-supervisor-session-coordinates-worker-sessions-and-feeds]]. The external consumer dispatches work to workers. The watcher only reads. It edits nothing, starts nothing and sends no instruction. It can run without a supervisor, and a supervisor can use its output.

## What exists today

- **Session list.** On 2026-11-29, `list_sessions(all=true)` showed 20 live sessions: 16 Claude sessions in 3 profiles (`stef`, `kat`, `albert`) and 4 Codex threads, in 6 repositories. Seven of the Claude sessions were in this repository, one of them in a linked worktree.
- **Fields of a row:** harness, session id, name, kind, `status` (`idle` or `busy`), `cwd`, repository. A row has no time of last activity and no count of tool calls.
- **Channel:** `post_notice`, `ask_session`, and commit-backup notices from a `Session-Id:` trailer.
- **Other records:** `usage.db` holds tool calls by (session, agent) pair. Boxes hold the work: `work-streams`, `bugs`, `frictions`.

## What is missing

1. **One picture.** No reader joins the session list, the commits, the worktrees, the gate slots and the usage records. Each session sees only its own part, plus the notices it receives.
2. **A clock.** The list says `busy` but not since when. A stall and a long gate run look the same.
3. **A rule set.** Nobody states which signal is worth the operator's attention.

## Candidate signals

Each signal must be checked against real data before it earns a rule.

- **Stall:** a session `busy` for longer than N minutes with no commit, no tool call and no notice.
- **Collision:** two sessions with the same file in their uncommitted changes, or one staged index with another session's files in it.
- **Orphan:** a linked worktree with no live session, or a gate slot leased by a dead session.
- **Silent channel:** a notice not delivered, or an `ask_session` to a profile that fails (the `albert` case in the external consumer entry).
- **Unpushed work:** a session that goes idle with uncommitted changes.
- **Cost:** tool calls or tokens per profile per day against a bound the operator sets.

## Output

One line per finding, in a hot view the operator already reads, or a pushed summary when a finding needs a person now. A quiet watcher says nothing: a clean result names the scope it examined and stays short, as the negative-result rule requires ([[2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays]]).

## What it costs

- **A new surface.** It adds one reader and one output. It replaces nothing today, because nothing does this job.
- **Read cost.** It reads other sessions' state. It must not read transcripts, so it cannot leak their content.
- **Alert fatigue.** Every false alarm teaches the operator to ignore the next one.

## Questions to explore

- Is the watcher a script on a timer, a hook that runs at each session start, or a long-lived session?
- Where do findings go: a `watch` stream box, the root ledger, or a push notification?
- Does it only tell the operator, or may it post a notice to the session involved (for example, "your index holds a peer's file")? A notice is data to the receiver, not an instruction.
- Which signals need a model, and which are plain rules over fields?

## What would show it wrong

A measured week where more than half of the findings need no action, or where the operator already saw each real problem first, by hand or from a session's own report. Also: if `status` plus one clock field closes the stall gap, the rest of the watcher adds little.

## Closed

The work moved to the external consumer on 2026-11-29, as this entry says. The design, its decisions and its progress live there, and nothing of it is left to decide in this repository.
