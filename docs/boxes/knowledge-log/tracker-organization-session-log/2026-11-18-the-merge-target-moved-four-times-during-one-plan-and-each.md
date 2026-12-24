---
kind: entry
status: done
title: The merge target moved four times during one plan, and each move cost a merge and a gate
closed: 2026-12-24
created: 2026-11-18
entry_kind: friction
log:
- '2026-12-24 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
---

## F-9 — The merge target moved four times during one plan, and each move cost a merge and a gate

**Valid:** dated 2026-11-18

**Observed:** during the box command plan (nine tasks, executed 2026-11-17 and 2026-11-18 in `.worktrees/box-command-20261117`) the shared branch `experiments` moved four times: 50, 12, 10 and 2 commits ahead of the feature branch at four checks. Each move needed a merge into the branch, and a new gate (about 10 minutes) on the merged tree, because the earlier green result covers only the tree it ran on. The last move, 2 commits that touched `src/tools/semantic/`, arrived after a green gate and before the merge.

**Cost:** four gate runs, about 40 minutes of wall-clock; none turned red. The risk is the other direction: a merge done on a stale green result would have carried unverified code to the shared branch.

**Cause (read, not tested):** `experiments` is the integration branch of about eight live sessions, and a long plan keeps a branch open for hours. Nothing in the process says when to stop merging the target in; the rule "re-run the gate on the merged tree" is in the controller's notes only.

**Rests on:** the ledger of the plan (removed with the worktree); `git rev-list --left-right --count experiments...<branch>` at each check; memory `box-pattern-state`.

**Index row:** | F-9 | 2026-11-18 | low | process-gap | open | **The merge target moved four times during one plan, and each move cost a merge and a 10-minute gate** — a green gate covers only the tree it ran on; no rule says when to stop merging the target in |

## Closed

Swept 2026-12-24: resolved by `docs/RELEASE.md` § *The gate runs once per release* and § *Integrating a Branch into a Moving `experiments`* ([[2026-12-20-the-full-gate-runs-once-per-release-on-experiments-a-branch]]).
