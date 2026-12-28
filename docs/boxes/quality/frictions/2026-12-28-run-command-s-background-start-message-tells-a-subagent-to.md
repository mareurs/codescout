---
kind: entry
status: fixed-verified
title: run_command's background start message tells a subagent to end its turn, though no wake reaches it
closed: 2026-12-28
created: 2026-12-28
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-12-28 inbox created codescout:f7cf2525-3013-4b43-8607-a939746fc0f4'
- '2026-12-28 inbox -> fixed-verified codescout:a4bd374f-e4bc-4d59-ae7c-57732cb67262'
session: f7cf2525-3013-4b43-8607-a939746fc0f4
severity: low
status_since: 2026-12-28
tool: run_command
---

**What:** the start hint in `spawn_background_command` (`src/tools/run_command/inner.rs`) is one text for every caller: "If the codescout-companion hook is active, end your turn: a wake message arrives when the job ends." A subagent gets no wake. The companion's subagent text says the opposite: run a long command in the foreground, do not start it in the background and poll.

**Seen:** read in the source on 2026-12-28; no caller branch. In the usage journals of two projects, 2026-12-21..26, 145 foreground waits of 5 s or more by subagents followed a `run_in_background` start by the same subagent (matched by handle, file or process pattern).

**Not measured:** whether the hint causes this.

**Idea, not decided:** at a subagent's background start, say to run the command in the foreground.

## Closed

**Fixed** in 605c171f8, 9c6b0b962, 71b494650 and 637300dc2 (branch `subagent-wake-hint`, not merged at this writing).

**Contract, read at the source:** no wake reaches a subagent. The companion's wake hooks exit when their input names an agent, its Codex intake takes only a root, and agy has no wake hook.

**Now:** a caller that the harness names as a subagent gets another start hint: do not end the turn to wait, do not start the job again, wait in the foreground with a `kill -0` loop on the job's process id (repeat it if it times out; the job goes on), and run the next long command in the foreground. The main agent and an unnamed caller keep their text, the 120-minute limit included.

| Caller | Signal | Longest wait |
|---|---|---|
| Claude Code | the companion's stamp, or its per-call record in auto mode | the caller chooses |
| OpenCode | the session's parent link | the caller chooses |
| Codex | `thread_source: "subagent"` in the turn metadata | 250 s |
| agy | a conversation id that is not the root's | 170 s |

**Foreground is the right advice for a Claude Code subagent:** in transcripts of 14 days, 1,526 `run_command` calls by subagents came back after more than 125 s, and 4 were moved to the background. For main sessions, 450 were moved.

**Tests:** `run_command` 537 passed, `prompts` 195 passed, `invocation_context` 16, `native` 64, clippy clean. Nine mutations, the old behaviour among them, each failed a test.

**Not supported or not seen:**
- With no process id, and on Windows, the hint offers a 45 s snapshot and says that nothing can wait for the end. No test runs the Windows branch.
- A subagent that its harness does not name gets the main agent's text.
- The Codex marker in the call metadata rests on one recorded run (0.172.0). No live Codex, agy or OpenCode subagent was tried, and macOS was not run.
- Whether the old hint caused the 145 foreground waits was not measured.
