---
kind: entry
status: open
title: 'T-42: write refused because a worktree exists (worktree guard): one extra turn, 64 of 103 pins go to the same root'
created: 2026-11-27
entry_kind: observation
log:
- '2026-11-27 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-27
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

Session: 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-27. Relates to [[T-37]], [[T-38]].
