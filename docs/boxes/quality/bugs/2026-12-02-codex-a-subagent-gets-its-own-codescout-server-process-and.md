---
kind: entry
status: open
title: 'Codex: a subagent gets its own codescout server process and does not start on the project its parent activated (suspected)'
anchors:
- src/tools/invocation_context.rs#codex_fields sha256:b50e80a393a7796c0fa6f3641af7504f1edd1f2f6037fee9686bdfb1d5b3049b
created: 2026-12-02
entry_kind: bug
log:
- '2026-12-02 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: med
status_since: 2026-12-02
---

**Measured (2026-12-02, codex-cli 0.172.0, one run).** A probe MCP server logged a parent call and a call from one spawned subagent. The two calls reached two server processes, each with its own `initialize`. `_meta.sessionId` was the same; the subagent's `_meta.threadId` differed, and `x-codex-turn-metadata` held `thread_source: "subagent"`, `subagent_kind: "thread_spawn"`, `parent_thread_id`.

**Reproduced 2026-12-24 (see Now).** A server process holds its own active project. So after the parent's `workspace(action="activate")` on a worktree or another repository, the subagent's unpinned call likely resolves to the process's starting project, and a write lands there. Not measured: the cwd of the subagent's process, and whether it replays anything of the parent's activation.

**Reproduce:** in a Codex session, activate a second checkout, spawn a subagent, have it call `workspace(action="status")` with no `workspace=`, and compare the project root with the parent's.

**Fix direction:** `_meta` carries `parent_thread_id`; the two processes could share the activated root through the per-user state directory. See `docs/superpowers/specs/2026-12-02-subagent-workspace-design.md`, which leaves Codex out of its first version.

**Workaround:** brief a Codex subagent with `workspace=<abs path>` on each call.

## Now

**Reproduced 2026-12-24** on codex-cli 0.179.0 and codescout `99589bf36`, with `codex exec` and two throwaway repositories: `home` (the session's start folder) and `other`. The parent activated `other`; its unpinned `pwd` answered `other`. It then spawned one subagent, which passed no `workspace`:

| run | hooks | did the subagent activate a project? | its `workspace(status)` and `pwd` | where its `echo > sub.txt` landed |
|---|---|---|---|---|
| 1 | on | yes, `home`, as its first call | `home` | `home` |
| 2 | off (`--disable hooks`) | no | `home` | `home` |

Run 2 is the proof: the subagent's process starts on the session's start folder and replays nothing of the parent's activation. The write succeeded, and no answer said that the parent works elsewhere. The subagent's `cwd` in its rollout file is `home` in run 1.

**A second cause, from run 1:** the companion's subagent bootstrap text (`subagent-guidance.mjs`, "PROJECT BOOTSTRAP") tells the subagent to activate the session's folder as its first call. So a fix in the server alone (an inherited root) would be undone by that call; the hook text must change with it.

**How often (measured 2026-12-27, this machine's Codex rollouts, 45 threads, 2026-04-22 to 2026-12-26):** 14 threads are subagents. The parent's active project differed from the child's start folder in 2 of them, and both are the reproduction runs above. So 0 of 12 real subagents, all started in one repository. Another machine or another way of working is not covered.

**Not measured:** an interactive Codex session.

## Proposal (2026-12-27, design only, nothing built; the operator decides)

The server already has the mechanism, built for OpenCode: `Agent::inherited_principal_root` walks from a caller to its parent through the saved roots (`agent_roots/`) and `agent_links/`. `CodeScoutServer::call_agent` leaves Codex out by name (`agent = None`), because each Codex subagent has a process of its own.

**A. The child inherits by `_meta`, in the server.**
1. The process of a root thread keeps the record `agent_roots/<threadId>` equal to its current default project: written on `activate`, and on the first call when it differs. The second half matters: a server that restarts on the start folder would else leave an old record, and the child would follow that.
2. `codex_fields` also reads `parent_thread_id` from `x-codex-turn-metadata`. A call that has one is a subagent, with its `threadId` as the key: its own saved root wins, else the parent's, else the session's root thread. An explicit `workspace=` wins over all, as today.
3. The subagent's `activate` goes through `activate_for_subagent`, as in the other harnesses. Cost: it refuses sub-project focus by id, which a Codex subagent can do today.
4. `subagent-guidance.mjs` in Codex takes the project of the bootstrap text from the parent's record when there is one, not from `cwd`. Without this step the text sends the subagent back to the start folder.

**B. The hook text only** (step 1 and step 4). Smaller, but it rests on the model following the text, and with hooks off the write still lands wrong without a word.

**C. Keep the workaround** (`workspace=` in the brief). No cost; one forgotten pin writes to the start folder.

**ADRs:** no conflict found. `2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id` leaves non-Claude clients out of its scope; A needs an amendment there that names the Codex key.

**Measure before building A:** that a root thread's `threadId` equals `sessionId`, what `session_id` holds in a real Codex `SubagentStart` payload, and a nested subagent.

**Recommendation:** C for now, on the count above; A when a real Codex session needs it. A is preferred to B, because only A works without the model's help.

**Revisit when:** a Codex session on real work activates another project or worktree and then spawns a subagent.
