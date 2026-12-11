---
kind: entry
status: recorded
title: 'T-42: write refused because a worktree exists (worktree guard): one extra turn, 64 of 103 pins go to the same root'
closed: 2026-12-11
created: 2026-11-27
entry_kind: observation
log:
- '2026-11-27 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
- '2026-12-11 open -> recorded codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-11
---

**Verdict:** friction without a catch we can count. The guard is removed (merged 2026-11-27, `99c43a10b`, patch-id `6e39f8c8da70a5657b816e27aec90d27e9be3f42`, with `6d9206a86`, patch-id `9f5274ae01967441075eb7871987ca8ef3e8db76`). Design: `docs/superpowers/specs/2026-11-27-worktree-write-not-refused-design.md`.

**Measured** (all `usage.db` under `~/work`, rows from 2026-11-21, `permissive` default; scripts `wt_next.py`, `wt_target.py`, `wt_path.py` attached):
- 218 refusals of family `worktree_activate_required`, 23.3 per 10k calls (the rate after the regime switch of 2026-11-21): `edit_file` 129, `create_file` 55, `edit_code` 21, `doc` 12.
- Next call of the same session: 103 repeat the call with `workspace=`, 31 `activate`, 48 meet the refusal again, 28 read something, the rest other tools.
- Of the 103 pins, 64 name the same root the refusal named (main checkout) and 39 a worktree.
- Refused paths: 155 relative, 16 absolute inside the active root, 30 inside a linked worktree.
- The guard fires in every session of this checkout: it lists about 30 worktrees.

**Not measured:** how many of the 39 worktree pins corrected a real mistake; writes that now land in the main checkout when the agent meant a worktree and the path parses either way ([[todo-tool-misbehaviors:BUG-050]] class); the price of one turn.

**Lenient design taken:** a write without `workspace=` lands in the active project and the answer carries `wrote_to`; `workspace=` (in every tool schema) and `activate` stay.

**Evaluation 2026-12-11** (13 full days, 2026-11-28 .. 2026-12-10). Adoption: 6,238 calls of `edit_file`, `create_file` and `edit_code` in this checkout, all from binaries that include `99c43a10b` (`git merge-base --is-ancestor`, no unknown SHA). `worktree_activate_required`: 0 (baseline 218), across 1,008 `usage.db` (`wt_next.py`). Pins after a write refusal (`wt_target.py 2026-11-28`): none (since 2026-11-21: 106, 66 to the root the refusal named). Not measured: a write that parses and lands in the wrong checkout when the agent meant a worktree ([[todo-tool-misbehaviors:BUG-050]] class); `usage.db` cannot see it. Verdict: the guard's removal cost no counted refusal and produced no reported wrong-checkout write.

Session: 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-27. Relates to [[T-37]], [[T-38]].

## Closed

Evaluated 2026-12-11: worktree_activate_required 0 after the change (baseline 218); no pin follows a write refusal. Figures in the entry.
