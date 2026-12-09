---
kind: entry
status: open
title: The worktree tracker asks a question that E6 ruling R7 already decided and E6a Task 5 already implements
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
---

## F-5 — The worktree tracker asks a question that E6 ruling R7 already decided and E6a Task 5 already implements

**Valid:** dated 2026-11-23

**Observed:** `docs/trackers/temp/box-writes-from-a-linked-worktree.md` (commit `a508ae1d0`) lists options A to D for box writes from a linked worktree and asks an exploring session to choose. It cites none of these, which already hold the answer:

- `docs/superpowers/plans/2026-11-23-artifact-identity-plan-e6-derived-writes.md`, operator rulings R3 (a linked worktree resolves in its own checkout and forks nothing) and R7 (box writes in a worktree: the refusal is lifted for unbatched boxes on both routes when the write gate is open; a batched box keeps the refusal; an unbatched `commit: new-entries` add commits on the worktree's branch).
- Commit `5c91e69a2` (2026-11-23 14:28, branch `feat/e6a-derived-writes-20261123`, worktree `.worktrees/e6a-derived-writes-20261123`), "box writes from a linked worktree on an opted-in checkout resolve in the worktree; batched boxes keep the refusal (E6a Task 5)". Read: `refuse_box_write_in_a_worktree` now returns `Ok` when `boxes::box_write_runs_in_a_worktree(doc.derived_writes_open(ctx), root, key)`; `box_root` returns the worktree root when the gate is open.
- Spec `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` § Worktrees and machines: the overlay (shadow rows, fork events, `merge_worktree`) is removed in E7.

R7 is option B of the tracker, with option D's split reduced to one existing key: `commit: batched` keeps the refusal.

**Gate facts for this repository (read):** the gate is `derived_writes_open` = `derived_checkout(ctx)` (production `ctx.derived` is `DerivedSource::Checkout`, `src/librarian/mod.rs:605` on the E6a branch) and `guard::opted_in(git_root)`, which needs the line `/.codescout/derived.db*` in the `.gitignore` committed at HEAD, and `CODESCOUT_DERIVED_WRITES` not `0`. `experiments` has that line (`.gitignore:89`), so this repository is opted in. Boxes with `commit: batched` today: `frictions`, `residuals`. All other boxes are `commit: new-entries`.

**Second drift (low):** `docs/research/2026-11-22-artifact-identity-e5-e8-rescout.md` § E7 says "No such refusal is in code on either tree". Commit `724226548` (2026-11-19) added it, and `git branch --contains` lists both `experiments` and `integration/identity-e4-e8-20261117`.

**Cost if missed:** an exploring session would design and maybe implement A, C or D on `experiments` while E6a changes the same functions (`refuse_box_write_in_a_worktree`, `box_root`, the CLI refusal sites) on the integration line: duplicated work and a merge conflict on a seam that is already decided.

**Remedy:** the tracker's open questions narrow to what R7 leaves: (1) whether the proposal's `laws` box may be `commit: new-entries` (then it works from a worktree after E6a) or needs `batched` (then it stays refused); (2) whether "a law is in force only after its branch merges" is acceptable, which is the meaning R7 gives; (3) when E6a reaches `experiments`, since S3 to S5 need it.

**Index row:** | F-5 | 2026-11-23 | high | plan-drift | open | **The worktree tracker asks a question that E6 ruling R7 already decided and E6a Task 5 already implements** |
