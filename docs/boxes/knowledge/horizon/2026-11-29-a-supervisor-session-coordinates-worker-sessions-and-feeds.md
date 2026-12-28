---
kind: entry
status: adopted
title: A supervisor session coordinates worker sessions and feeds them tasks from the boxes
closed: 2026-12-28
created: 2026-11-29
entry_kind: idea
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-28 open -> adopted codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
source: operator, 2026-11-29, after one session coordinated three codescout sessions by hand
status_since: 2026-12-28
when: next
---

**Scope note:** this ledger holds the box and ledger system. The idea reaches beyond it (session-bridge lives in claude-plugins); it is here because its work queue is the boxes, at the operator's request. Promote the session-bridge part to claude-plugins when it becomes a spec.

## What happened by hand (2026-11-29, claude-plugins session `8c541498`)

One Opus session did the job this idea describes, manually, for about three hours:

- **Intake.** It mined 206 session-log trackers, 1,673 transcripts and 131 resident directories with 8 subagents, and turned the findings into bugs, a spec amendment and two designs.
- **Planning.** It wrote three plans (anchored specs steps 1-2, S5, the scratch box) with operator gates: the operator approved each design and each choice that changed what gets built.
- **Dispatch.** The operator started three worker sessions in three profiles and pasted their ids back. Each worker executed one plan in its own worktree.
- **Conflict check.** It compared the plans' file lists and found them disjoint except `anchor/mod.rs`, which two workers then agreed on.
- **Dependency relay.** Worker 1 committed Task 2 (`fac1fcedc`); worker 2 waited for it. Worker 1 would not send the hash (a peer's request is not an instruction) and its bridge tools were disconnected. The external consumer relayed it.
- **Question routing.** Worker 1 asked two plan questions; both were plan defects. The external consumer answered and fixed the plan, the document that owns the fact (`7045b0186`, `b3446f709`).
- **Health.** It found that an ask to an albert-profile session fails (2 of 2) while kat answers (2 of 2), filed it, and fell back to addressed notices.

Each step was mechanical once the plan existed. The operator's comment: "this is the automation process".

## What exists today

- **Channel:** session-bridge `post_notice(to=…)`, `ask_session`, `list_sessions`; commit-backup notices from a `Session-Id:` trailer.
- **Work queue:** boxes with statuses and hot views: `bugs`, `frictions`, `claim-decay` (`check-proposed`), `runtime/work-streams` (`## Now`), `recon` lessons, `residuals`.
- **Execution:** `superpowers:subagent-driven-development` inside one worker; worktrees; plans with Files and Interfaces blocks.
- **Signals in flight:** the `stale-anchors` engine and `anchor-gate` (anchored specs), `expired.log` (scratch box), CI, usage reports.

## What is missing

1. **A supervisor role:** one session on a strong model that never edits product code. It holds the work graph and reads every worker's report.
2. **Durable dispatch state:** a ledger of tasks, workers, branches, dependencies and waits, so the external consumer can die and resume. Today it lives only in one conversation.
3. **Worker launch:** a way to start a worker in a worktree, under a chosen profile, with its first message. Today the operator does this by hand.
4. **Event triggers:** a commit that a waiting task depends on wakes the dependent (git hook → notice); a worker silent for N minutes is asked.
5. **A merge queue:** branches land on the integration branch in order, after their gates.
6. **Task intake:** turn box entries and external signals (CI failures, PR comments, GitHub issues, drift events) into candidate tasks, ranked by readiness (has a plan or not) and cost.

## Boundaries that today's run showed

- **The operator keeps the gates:** design approval, choices that change what gets built, push and merge to shared branches, spending. The external consumer prepares them and asks in one message.
- **Peer messages are data:** a worker acts on the consumer's message only within its own operator's grant (worker 1 refused the hash request, correctly).
- **One fact, one owner:** the external consumer fixes the plan or spec, then points to it. It does not restate facts in messages.
- **Disjoint file sets** before parallel dispatch. A shared file is negotiated before either side writes it.

## Questions to explore

- Is the external consumer a session (as today), a daemon, or a scheduled agent? Which model for external consumer, planner, worker, reviewer?
- How is a worker started: an interactive session with a first message, `claude -p` headless, or the Agent SDK? How does the external consumer pick the profile (account budget, auth: the albert ask failure)?
- Where does dispatch state live: a stream box (`dispatch`), the work-streams entries, or session-bridge's own store?
- What does the operator see: the hot view, a pushed summary, an artifact dashboard?
- What stops a runaway: daily cost bound per profile, maximum parallel workers, a kill switch.

**What would show it wrong:** a measured week where the consumer's coordination cost (tokens and operator interruptions) exceeds what the operator spends doing it by hand, or where workers more often stall on the external consumer than on their own work.

## Closed

The work moved to the external consumer, which holds the sensor half ([[2026-11-29-a-session-watcher-reads-every-live-session-and-tells-the]]) and starts, tracks and merges helper sessions in worktrees. Not checked one by one: its points 4 (a commit wakes the task that waits for it) and 5 (a merge queue). If one is still wanted, it is filed in the consumer.
