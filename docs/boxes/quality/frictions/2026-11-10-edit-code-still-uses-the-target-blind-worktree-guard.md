---
kind: entry
status: wontfix
title: '`edit_code` still uses the target-blind worktree guard'
closed: 2026-11-28
created: 2026-11-10
entry_kind: friction
fr: FR-6
friction_kind: gate-too-strict
log:
- '2026-11-28 open -> wontfix codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: med
status_since: 2026-11-28
tool: edit_code
---

## FR-6 — `edit_code` still uses the target-blind worktree guard

**Valid:** dated 2026-11-10

**Kind:** gate-too-strict · **Tool:** `edit_code` · **Severity:** med

**Status:** open

**Fix:** committed in `824ecf61c` (patch-id `c9e15516f2c71db5f935cadeee1503c1da5ff71b`), 2026-11-11. `edit_code` guards the write target, not the session, against the worktree rule. Not yet seen on a rebuilt server.

`edit_code` refuses writes with `worktree_activate_required` even when the target lies outside every worktree. 20 rows, 15 sessions, 2026-10-15 to 2026-11-09. Post-fix examples: row 262016 (2026-11-04, a file under `/tmp/codex-wake-review/`) and row 269790 (2026-11-06). Cause, verified at the source: `edit_code.rs:239` calls `guard_worktree_write(ctx)`, the session-level guard, while `create_file.rs:62`, `edit_file/mod.rs:538` and `approve_write.rs:48` call the target-aware `guard_worktree_write_for_target`. The 2026-10-26 fix covered three of the four write tools. The next call after the 20 refusals was `workspace(activate)` 8 times, `run_command` 4 times (once a `cp` into `/tmp`), and another blocked `edit_code` 4 times.

**Detail:** [edit-code-worktree-guard-ignores-the-write-target.md](../../../trackers/frictions/edit-code-worktree-guard-ignores-the-write-target.md)

**Index row:** | FR-6 | 2026-11-11 | med | gate-too-strict | edit_code | open | **`edit_code` still uses the target-blind worktree guard** — edit_code.rs:239; the 2026-10-26 fix reached three of four write tools |

## Closed

The guard is gone. 99c43a10b (2026-11-27, ancestor of HEAD) removed guard_worktree_write, guard_worktree_write_for_target and the ack handle, and edit_code.rs no longer calls any worktree guard. 824ecf61c had made it target-aware earlier. No producer of worktree_activate_required remains in src except the usage/db.rs history classifier.
