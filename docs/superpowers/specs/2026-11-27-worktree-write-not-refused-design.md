---
status: done
---

# A write is not refused because a worktree exists

**Status:** design, 2026-11-27. Follows IL-1 and IL-2 (`2026-11-26-il1-serve-the-range-design.md`, `2026-11-26-il2-apply-structural-edits-design.md`).

## Decision

`guard_worktree_write` and `guard_worktree_write_for_target` stop refusing. A write whose call has no `workspace=` pin lands in the active project, the session's "current worktree", and the response already says where it landed (`wrote_to`, `annotate_write_root` in `src/tools/core/types.rs`). To write in another checkout, pin it on the call (`workspace=<abs path>`, in every tool's schema); for longer work there, `activate`.

## Why (measured, `docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py --all`, 2026-11-21 on, `permissive` default)

- 218 `worktree_activate_required` refusals, 23.3 per 10k calls: the highest rate of the guards not yet treated (`edit_file` 129, `create_file` 55, `edit_code` 21).
- The next call of the same session: 103 repeat the call with `workspace=` (64 of them to the very root the refusal named), 31 `activate`, 48 meet the same refusal again.
- Refused paths: 155 relative, 16 absolute inside the active root, 30 inside a linked worktree.
- The guard fires in every session of this checkout, because it lists about 30 worktrees. Its condition is a property of the repo, not of the session (the same reason an earlier refusal design was rejected: `docs/issues/archive/2026-08-27-edit-code-writes-to-session-default-not-pinned-workspace.md`).

## IRON LAW cost

Costs 6 (lenient) in the agent's favour and 1 (simplicity): one guard, two functions and a handle route go away. Costs nothing on 2, 4 and 5. The refusal's teaching ("pin the call") moves to the schema, which every agent already reads, and to `wrote_to`, which every unpinned write in such a repo already carries.

## What changes

- Remove `guard_worktree_write`, `guard_worktree_write_for_target`, `target_outside_known_projects` and their seven call sites (`create_file`, `edit_file`, `edit_code`, `edit_markdown`, `approve_write`, two in `src/librarian/adapter.rs`) plus `src/cli/call.rs` and `src/peer/server.rs` references.
- Remove the `@ack_*` mint for `worktree_activate_required` in `src/server.rs` and its test file `src/server/worktree_ack_tests.rs`.
- Keep the classifier arm `worktree_activate_required` in `normalize_err_family` for history, as IL-2 kept `il2_structural_edit`.
- Keep `workspace=` and `activate` unchanged. Keep the write-outside-root gate: it judges the target path against known roots and is not this guard.

## What stays unmeasured

- Writes that land in the main checkout when the agent meant a worktree and the path parses either way. The first cost is one visible `wrote_to`. No probe counts them ([[todo-tool-misbehaviors:BUG-050]] class).
- A subagent that activates another project changes "current" for the whole server. That risk exists today and this change does not touch it.

## Evaluation

A box entry in `runtime/runtime`, `blocked`, `revisit_by` 14 days after the merge. It starts with the adoption check (`codescout_sha` is a descendant of the merge commit), then counts `worktree_activate_required` rows (expected: none on new binaries) and the `workspace=` pins that follow a write to the main root (expected: fewer).
