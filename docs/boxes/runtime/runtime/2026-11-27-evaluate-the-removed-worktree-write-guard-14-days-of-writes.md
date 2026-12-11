---
kind: entry
status: done
title: 'Evaluate the removed worktree write guard: 14 days of writes after 99c43a10b'
closed: 2026-12-11
created: 2026-11-27
entry_kind: measurement
log:
- '2026-11-27 blocked created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
- '2026-12-11 blocked -> done codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-11
topics:
- tool-usage
- worktree
---

**Waits on:** 14 full days of `usage.db` rows from binaries that include the change, merged into `experiments` on 2026-11-27 as `99c43a10b` (patch-id `6e39f8c8da70a5657b816e27aec90d27e9be3f42`) with `6d9206a86` (patch-id `9f5274ae01967441075eb7871987ca8ef3e8db76`). Evaluate on 2026-12-11 (`revisit_by`). Spec: `docs/superpowers/specs/2026-11-27-worktree-write-not-refused-design.md`. Baseline and scripts: entry `codescout/tool-usage-patterns` T-42 (`2026-11-27-t-42-write-refused-because-a-worktree-exists-worktree-guard`), its `files/` folder (`wt_next.py`, `wt_target.py`, `wt_path.py`).

**Step 1, adoption, before any comparison.** Sessions run different binaries. Count calls per `codescout_sha` since 2026-11-28 and test each with `git merge-base --is-ancestor 99c43a10b <sha>`. A `worktree_activate_required` refusal after the merge can only come from a binary that lacks the change: its count against `edit_file`/`create_file`/`edit_code` calls is a second reading of adoption. If fewer than 80% of those calls come from binaries that include the change, move `revisit_by` out one week (`codescout box runtime/runtime edit <entry> '{"fields":{"revisit_by":"<date>"}}'`) and stop.

**Step 2, read** (all `usage.db` under `~/work`; baseline 218 refusals from 2026-11-21 to 2026-11-27, 23.3 per 10k calls):
- `worktree_activate_required` rows on binaries that include the change: expected 0.
- Writes with `workspace=` right after a write to the main root: baseline 64 of 103 pins went to the root the refusal named; expected to disappear. `wt_target.py` prints the split.
- `activate` calls per day that follow a write refusal: baseline 31 in the window; expected to fall.
- Blind spots: `usage.db` cannot show a write that parses and lands in the wrong checkout when the agent meant a worktree ([[todo-tool-misbehaviors:BUG-050]] class); `wrote_to` names the active root even for an absolute path inside a linked worktree (review finding, minor); `input_json` is empty for rows of a server without `--debug`.

**Done when:** the figures are written in T-42, T-42 is closed `recorded` with the verdict, and this entry is closed `done`. If a wrong-checkout write is reported, file a decision here and reopen the guard question.

## Closed

Evaluated 2026-12-11. Adoption 100% (6,238 write calls, all on binaries with 99c43a10b). worktree_activate_required: 0 (baseline 218). Pins after a write refusal since 2026-11-28: none. Not measured: wrong-checkout writes (BUG-050 class). Figures in T-42, closed recorded.
