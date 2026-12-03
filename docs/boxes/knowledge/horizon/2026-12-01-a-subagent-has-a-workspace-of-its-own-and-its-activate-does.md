---
kind: entry
status: adopted
title: A subagent has a workspace of its own, and its activate does not change the main agent's active project
closed: 2026-12-03
created: 2026-12-01
entry_kind: idea
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-03 open -> adopted codescout:648b7f33-a105-4903-aafc-63966f8241ed'
source: operator, 2026-12-01
status_since: 2026-12-03
when: next
---

**Idea (operator, 2026-12-01).** A subagent gets a workspace of its own: it can activate another project, and the main agent's active project does not change.

**What exists today.**
- One active project for each server process. `workspace(action="activate")` replaces it for every caller. `docs/architecture/companion-plugin.md` tells the main agent to brief a subagent with `workspace=<abs path>` on each call, and never with `activate`. It calls unpinned concurrent use unsupported (decided 2026-10-16).
- The pin works, but it costs one parameter on every call, and the guides, the openers and the hooks describe the server's project. The friction [[2026-11-25-a-subagent-cannot-work-in-a-different-project-the-active]] is open on that.
- The server already receives the caller: `principal-stamp.mjs` of the companion sends `<session_id>/<agent_id>`, and `src/server.rs` reads `agent_id`. It serves usage rows, guide delivery and the `_workspace_notice` warning. I did not read whether it can select a project.
- The pieces that are global today: `workspace_override` is resolved per call, and the default active project is process state. The incident of a subagent's `activate` that broke the parent's writes is `docs/issues/archive/2026-08-23-subagent-activate-mutates-parent-active-project.md`.

**What is missing.** A default project per principal: an `activate` from a subagent sets only its own. Without a stamp (Codex, no plugin) today's behaviour stays.

**Questions for the operator and the design.**
- What ends a subagent's workspace: its end, a time limit, or the end of the session? The server has no reliable end signal (not checked).
- Which of the surfaces follow the principal: prompt text, hints, guides, buffers (`@cmd_*`), read-only flags, `approve_write` roots, the write lock?
- What does it cost: more resident projects and language servers on one process?

**Would show it wrong:** an agent that still names `workspace=` when it has a default of its own, or the memory of a second language server per subagent.

**Related:** [[2026-11-25-a-background-claude-code-session-runs-a-plan-in-a-named]] (a separate session bound to a folder, the same limit).

## Closed

**Promoted to:** `docs/superpowers/specs/2026-12-02-subagent-workspace-design.md`. Built and merged: codescout `eef170f04`, claude-plugins `05c24c3e`. A live session on 2026-12-03 gave `moved: this subagent`; the main project did not move.
