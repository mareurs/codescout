---
kind: entry
status: done
title: 'Launcher: what the last review of the recovery after a server''s death left open (three small gaps, three missing tests)'
closed: 2026-12-28
created: 2026-12-26
entry_kind: residual
log:
- '2026-12-26 open created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-28 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-28
---

The launcher's recovery after a server died (`src/launcher/pump.rs`, `src/agent/default_project.rs`, the gate in `src/server.rs`) passed its last review on 2026-12-26 with nothing serious open. These stay. The reviewer saw 1 to 3 with the real server.

**Gaps**
1. An activation by bare id clears the loss in the wrong workspace (`focus_target`, `src/tools/config/mod.rs`). Start in A, activate B, then its member `api`; the server dies. `workspace(activate, "api")` then opens A's member of the same name. The answer names the path, but a write sent together with it lands there. Fix: while the project is lost, refuse an activation by id and name the full path.
2. The path in the refusal does not restore a workspace member: `path="/B/api"` opens it as a project of its own, so its memories go to another folder. Files are the right ones. Fix: the slot also names the workspace.
3. When the active project was a member of the start project, a subagent without a root follows the hint and is refused again ("sub-project focus is per server"). `workspace=` gets it out. Fix: the hint for a subagent names `workspace=`.
4. `resources/read` (for example `project://summary`) is not gated: it answers for the start project while the project is lost.

**Missing tests** (the code is right, by reading and by a probe)
- A server killed in `Taking`: the third one must get the same `moved`, and each held call one answer.
- A call of a subagent without a root while the project is lost is refused.
- The slot of a dead server is read before its process is collected.

**Do first:** gap 1 with its test, and the test for `Taking`.

## Closed

All 4 recovery gaps and all 3 missing tests implemented on fix/launcher-recovery-gaps (483d26632, 16b2af39d, c27dd6b38), approved by adversarial Claude Opus review (r3 APPROVE), and merged into experiments at 20c4d5bde. Also closed non-absolute workspace= pin bypass and gated resources/list while permitting static doc:// reads; updated anchored context-map entry 2026-12-26-the-agent-of-a-session-reads-that-its-server-was-replaced-or.
