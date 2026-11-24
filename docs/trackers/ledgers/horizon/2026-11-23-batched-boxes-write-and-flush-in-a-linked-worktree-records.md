---
kind: entry
status: adopted
title: 'Batched boxes write and flush in a linked worktree: records per checkout, the flush commits on that checkout''s branch'
closed: 2026-11-24
created: 2026-11-23
entry_kind: idea
log:
- '2026-11-23 open created codescout:ef7129b4-315f-48f6-a643-7d5ac9b2c3e3'
- '2026-11-24 open -> adopted codescout:ef7129b4-315f-48f6-a643-7d5ac9b2c3e3'
source: session 2026-11-23 (Snow Lion + reconnaissance), after memory-architecture-session-log F-5
status_since: 2026-11-24
when: now
---

**Rests on:** [[2026-11-23-artifact-identity-plan-e6-derived-writes]] (ruling R7, E6a Task 5, `5c91e69a2`), [[2026-11-22-box-batched-commits-design]] (D1, D4, D5, D6)

**Planned:** today (2026-11-23), after E6a reaches `experiments`.

## What exists today (read 2026-11-23)

- E6a R7 lifts the worktree refusal for unbatched boxes when the write gate is open, and keeps it for `commit: batched` boxes. R7 says: "Cost if wrong: a batched box needs a later slice." This entry is that slice.
- The batch code is root-relative: `BATCH_DIR` is joined to the root it is given (`src/cli/boxes/batch.rs:210,256`). The ignore rule is the folder's own `.gitignore` of `*`, written by `make_state_dir`, so a worktree's record folder stays out of git too.
- Publish holds are shared: `git rev-parse --git-path refs/holds/x` in a linked worktree names the main checkout's `.git/refs/holds/x`, so `hold_exists` sees the same holds from a worktree.
- Four gates tie batched boxes to the main checkout: the write refusal (core verbs, and `run_verb.rs:374` for script verbs; spec D1, D6), the flush refusal (`flush.rs:807`, reason in `worktree_refusal` `flush.rs:753`: the commit lands on the worktree's branch), the dead-session sweep (`pending.rs:239`, D5), and the companion `Stop` hook (`codescout-companion/hooks/box-flush-stop.mjs:52-55,193`), which resolves the main checkout with `--git-common-dir` and looks only in its `.codescout/state/batched/`.

## What is missing

1. Writes: drop the batched condition from `box_write_runs_in_a_worktree` (E6a) and from `run_verb.rs:374`; records land in `<worktree>/.codescout/state/batched/<sid>.jsonl`.
2. Flush: drop the refusal at `flush.rs:807`; `flush(root=<worktree>)` commits on that worktree's `HEAD` with the private-index technique.
3. The `Stop` hook: it knows only `cwd` (the launch directory), and a session can work in a worktree through a `workspace` pin. It must scan `git worktree list --porcelain` for a record file of the session (or of the same `pid`) and run `codescout box --project <wt> flush --session <id>` for each. About 45 worktrees here; the cost against the 2 s budget of the spec is not measured.
4. Sweep: a box call in a worktree sweeps that worktree's own dead records. Open choice: whether a main-checkout box call also lists (not commits) pending records of other worktrees, for anti-goal 4 ("records pile up and nobody sees them").
5. Docs: amend D6 of the batched-commits spec, the box core card and the R7 guide text.

## Meaning

A batched entry belongs to the branch it was written on, as R7 gives for `new-entries` boxes. A friction filed on a branch reaches `experiments` at the merge; an abandoned branch takes its batched entries with it.

## Not verified

- `git worktree remove` without `--force` refuses a worktree with untracked or modified files (git's documented rule), so pending entry files should protect their worktree. Not tested here.
- What the MCP route does with a batched box in the main checkout today (the E6a seam scout: "the MCP route has no notion of batched boxes").
- Demand: the tracker `docs/trackers/temp/box-writes-from-a-linked-worktree.md` counted 2 refused box calls in 30 days.

## What would show it wrong

A friction or residual lost with an abandoned branch, or the hook scan adding more than about 2 s to a stop.

## Coordination

The S1 plan (`docs/superpowers/plans/2026-11-23-repo-memories-s1-laws-box-and-write-rules.md`, Tasks 1, 3, 4, 8) and E6a Task 5 change the same files (`src/memory/intent/boxes.rs`, `src/tools/memory/intent.rs`, `src/cli/boxes/{read,write}.rs`). Safe order: E6a, then S1 rebased on it, then this slice.

## Closed

Built on branch `feat/batched-worktree-20261124`: a batched box writes, records and flushes in a linked worktree when the write gate is open, and the Stop hook flushes every checkout that holds the session's records. The worktree rule is the write gate for every box; records live in the checkout that wrote them. Spec D1, D4, D5 and D6 of the batched-commits design are amended.

**Promoted to:** [[2026-11-24-batched-boxes-in-a-linked-worktree]]
