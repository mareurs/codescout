---
id: '2f6b6a8bcc9150c7'
kind: bug
status: fixed
title: the subagent bootstrap tells every worktree subagent to activate, so parallel subagents race on the shared active-project slot
tags:
- cluster/doc-contradicted-by-code
closed: 2026-11-03
opened: 2026-10-26
owner: marius
related:
- docs/issues/2026-11-03-agent-worktrees-are-cut-from-origin-head-not-experiments.md
severity: medium
---

# BUG: the subagent bootstrap tells every worktree subagent to `activate`, so parallel subagents race on the one shared active-project slot

## Summary

`claude-plugins:codescout-companion/hooks/subagent-guidance.mjs` injects `PROJECT BOOTSTRAP: workspace(action="activate", path="<own root>") is your FIRST codescout action` into every subagent. For a subagent that runs in its own git worktree, `<own root>` is that worktree. Several subagents started together therefore activate several roots in the same second, and activation is process-wide, so each unpinned call after the last activation resolves against the last writer's worktree. `get_guide("workspace-state")` says the opposite: "Brief subagents to pin; do not brief them to activate."

## Class fit

The repo's guide and the companion plugin's injected text give contradictory instructions for the same situation. That is the doc-contradicted-by-code trait. It differs from the class's other members because one side is prose in another repository that the server cannot see or test, so no test in this repo can pin the agreement.

## Symptom (Effect)

Subagents fail to read files that exist in their own worktree, because the error shows they searched another agent's worktree. `path_not_found` and `memory_target_not_found` bursts follow.

## Reproduction

Observed, not constructed. Session `5b936994-5ce8-41f4-9839-f615e56f3efd`, 2026-10-24:
1. Ten subagents each called `workspace(action="activate")` on their own `.claude/worktrees/agent-<id>` between 03:08:14.027 and 03:08:17.894 (3.9 s).
2. At 03:08, subagents `aa685925`, `a4d168bd` and `aa922711`, calling `read_file` with no `workspace=` pin, got `file not found … (searched …/.claude/worktrees/agent-a1ec5bbc4107d1c6b/docs/issues/…)`. `a1ec5bbc` is another agent's worktree, one of the ten.
3. Subagent `aac3dcf3` pinned `workspace=` to its own worktree and searched its own tree, so pinning resolves the root.

## Environment

codescout `experiments`; companion plugin `hooks/subagent-guidance.mjs` lines 44-52 (read 2026-10-26). `usage.db`: 246 `workspace(activate)` calls across 101 sessions in 2026-09-27..2026-10-26, 143 of them from subagents.

## Root cause

Two causes, found separately.
- **A (race, verified):** the hook prescribes `activate`; activation moves the process-wide default; concurrent subagents overwrite each other. The project declared unpinned concurrent use unsupported on 2026-10-16 (`docs/issues/archive/2026-09-24-residual-subagent-activate-displacing-home-default.md`, option 2, documentation plus a notice) and declined options A (refuse subagent `activate`) and B (per-principal default), adding "should the soft form prove insufficient, the design notes for A and B are in this file's § Fix". The hook still prescribes the unsupported pattern.
- **B (base mismatch, subagent finding, partly verified):** after pinning, the subagent still got `file not found`, because the parent briefed paths from the main checkout and the worktree HEAD (`5a8b14691`) predates the archive move `8f480f02f`. Not verified by the controller beyond the pinned failing row above.

## Evidence

- `usage.db` rows above (query `tool_calls` where `tool_name='workspace'`, `session_id='5b936994…'`, 2026-10-24 03:08).
- The same session produced 18 `path_not_found` errors in one minute and 8 `memory_target_not_found` "topic not found" errors (worktree has fewer memory topics than main; subagent finding).
- The same pattern shows in sessions `500c9b13` and `e98b5705` (10-16..19; 57 and 18 `path_not_found`).
- `get_guide("workspace-state")` lines 140, 183 and 189: "subagents that activate different workspaces race — last writer wins"; "Brief subagents to pin; do not brief them to activate."

## Hypotheses tried

Whether the soft notice ("warns the switcher; tells the harmed party once per move") fired in the 10-24 burst: not checked.

## Fix

Parts 1 and 2 are committed in `claude-plugins` as `968f7b9` (an ancestor of `origin/main`) and shipped in codescout-companion 1.20.21 (`1db0234`). Verified 2026-10-29: all four profiles' `installed_plugins.json` record 1.20.21 with an `installPath` under their own cache, and a read-only review ran the three test suites green (25, 43, `run-all.sh` exit 0). Part 3 has no code fix. Status stays `open` for one reason. A subagent dispatched 2026-10-29 was still told to `activate` by its bootstrap; whether that profile loaded an older hook or its cwd was not a linked worktree was not checked. The second reason, a pin that differs only by symlink, is closed: see § Resume.

**A text-only change to the bootstrap was not enough** (checked 2026-10-26). `claude-plugins:codescout-companion/hooks/worktree-write-guard.mjs` denies `edit_code`, `edit_file` and `create_file` in a worktree while `.cs-worktree-pending` exists in the worktree root. It never looked at a `workspace=` pin on the call. Only `cs-activate-project.mjs` deletes the marker, and only on `activate`. A subagent told to pin would still have been blocked from writing.

1. **Done.** `subagent-guidance.mjs`: a subagent whose cwd is in a linked worktree is told to pin every call with `workspace="<toplevel>"` and not to `activate`. A main checkout still gets the `activate` text. The worktree test compares RESOLVED `--git-dir` and `--git-common-dir`. From a subdirectory of a main checkout git prints the first absolute and the second relative (`../../.git`), so a string compare misclassified that case as a worktree. The existing `tests/test-subagent-guidance.sh` caught this.
2. **Done, narrower than first written.** `worktree-write-guard.mjs` lets a write through when `tool_input.workspace` is an absolute path that resolves to the worktree root. A pin to the main repo, a sibling worktree, an empty string, a relative path or a prefix-sibling path is still denied. I did not accept "a path under it", because a pin names a project root, not a subdirectory.
3. **No code fix.** The parent's brief must give paths valid in the worktree's base commit (cause B above). A hook cannot enforce that. The new bootstrap text tells the subagent to check that its paths exist in the worktree.

Tests: 9 new cases in `codescout-companion/hooks/worktree-write-guard.test.sh` (25 total, the 4 self-pin cases failed first). In `tests/test-subagent-guidance.sh` the worktree case was rewritten to the new contract and 4 cases were added (43 total; the main-subdirectory case failed first against my first draft). `tests/run-all.sh` passes in full.

The same string compare is still in `worktree-write-guard.mjs`. From a main-checkout subdirectory it takes the main repo for a worktree. It only matters if a `.cs-worktree-pending` file exists in the main repo's root, so I left it.

## Tests added

None. A test in the companion repo would assert the injected text for a worktree cwd names `workspace=` and does not instruct `activate`.

**Added 2026-11-03:** the tests above are in the fix commits, in `claude-plugins`. `968f7b9` adds 35 lines to `codescout-companion/hooks/worktree-write-guard.test.sh` and changes 27 lines in `tests/test-subagent-guidance.sh`. `2dca6fa` adds the two symlink-pin cases (`pin-symlink-to-self`, `pin-symlink-to-sibling`) to `worktree-write-guard.test.sh` (§ Resume). The "None" above was written before those commits existed.

## Workarounds

Brief each subagent explicitly to pin `workspace="<abs worktree>"` on every call.

## Resume

Found by the 2026-10 friction deep dive (`docs/research/2026-10-26-friction-deep-dive.md`, groups G3 and G4). Cite the fix as `claude-plugins:codescout-companion/hooks/subagent-guidance.mjs`.

The code, the release and the installs are done. Parts 1 and 2 are in `claude-plugins:968f7b9`. On 2026-11-01 all four profiles' `installed_plugins.json` record `1.20.26` with an `installPath` under their own cache, and `plugin.json` in the source says `1.20.26`. The installed `1.20.26` copy in `~/.claude-stef` carries both changes: `subagent-guidance.mjs` has 3 `workspace=` lines and `worktree-write-guard.mjs` has 1 `tool_input.workspace` read.

The symlink gap is closed by a test, `claude-plugins:2dca6fa` (local, not pushed). `pin-symlink-to-self` and `pin-symlink-to-sibling` pass 27 of 27, and `tests/run-all.sh` passed in full. A mutant that compares the pins as plain strings fails `pin-symlink-to-self` and no other case.

One item stays open. To close it, run a worktree subagent campaign and confirm the bootstrap does not tell the subagent to `activate`, and that no write is blocked. The 2026-10-29 observation of a subagent told to `activate` is unexplained: it is not known whether that profile loaded an older hook or whether its cwd was not a linked worktree.

## Re-verification 2026-10-30

A subagent dispatched on this date in a linked worktree (`.claude/worktrees/agent-a88be249b09c25d52`) received the new bootstrap: "do NOT call workspace(action=\"activate\")" and "pin EVERY codescout call with workspace=<abs worktree>". So the companion hook change is live for that profile; the 2026-10-29 observation of the old text is not reproduced. Cause B reproduced: that worktree was cut from `5a8b14691` (July), while the issue files the brief named exist only on `experiments`; the subagent had to `git reset --hard` its own branch to `experiments`. No code in this repo changed. Still open: a pin that differs only by a symlink in the companion's write guard (companion repo, not touched here), and the base-commit mismatch, which the worktree creator owns.

## Cause A closed, cause B open (2026-11-02)

**Cause A (the activate race) is fixed in `claude-plugins`.** Both commits verified with `git -C /home/marius/work/claude/claude-plugins show --stat <sha>`, patch-ids from `git show <sha> | git patch-id --stable` in that repo:

| commit | what | patch-id |
|---|---|---|
| `claude-plugins:968f7b9cf88a435af984697ca5252bd5d96423b8` | parts 1 and 2: `subagent-guidance.mjs` tells a linked-worktree subagent to pin and not to `activate`; `worktree-write-guard.mjs` passes a write whose `workspace=` pin resolves to the worktree root (4 files, +116 -6) | `d122a6a45c035ecf08eb2e4431713e3bdfbbace8` |
| `claude-plugins:2dca6faef2040ea58960b58ef64c0f7764828d68` | the symlink pin test, `worktree-write-guard.test.sh` (+9) | `edce26168b0c3f94c5ec3e6b4c9958600fa0e1ab` |

Both are ancestors of `origin/main` (`merge-base --is-ancestor`, 2026-11-02). § Resume calls `2dca6fa` "local, not pushed"; that is no longer true. On 2026-11-02 all four profiles' `installed_plugins.json` record codescout-companion `1.20.27`, each with an `installPath` under its own cache. The installed `subagent-guidance.mjs` and `worktree-write-guard.mjs` in `~/.claude-stef` are byte-identical to `origin/main` (`cmp`). In all four profiles the two files carry 3 `workspace=` lines and 1 `tool_input.workspace` read. The open item in § Resume, a worktree subagent told to `activate`, was not reproduced on 2026-10-30 (§ Re-verification 2026-10-30).

**Cause B (the base mismatch) is still open.** A worktree cut from an old base commit does not hold the paths the parent briefed from `experiments`, so `read_file` misses even with a correct pin. It reproduced on 2026-10-30 (worktree base `5a8b14691`). No hook can enforce it. The worktree creator owns it. The base matches the default branch: on 2026-11-02 `git rev-parse master` and `git rev-parse origin/master` both give `5a8b146917ca9ae72bf75161e39337d2ef34e280`, and `git symbolic-ref refs/remotes/origin/HEAD` gives `refs/remotes/origin/master`, so the agent worktrees were cut from the default branch's commit, not from `experiments`. Which ref the harness actually reads is not verified. The smallest candidate step is `git remote set-head origin experiments` (undo: `git remote set-head origin master`); it needs the user's approval and has not been run.

The status is not changed here. The user decides whether cause A plus open cause B is `fixed` or `mitigated`.

## Decision 2026-11-03

**Decision (made by the main session on the operator's behalf):** cause A is fixed, so this record is set to `fixed`. Cause B is filed as its own bug, `892d22784432cf8b` (`docs/issues/2026-11-03-agent-worktrees-are-cut-from-origin-head-not-experiments.md`), which stays `open`.

**Facts re-checked 2026-11-03:** in `/home/marius/work/claude/claude-plugins`, `git show <sha> | git patch-id --stable` gives `d122a6a45c035ecf08eb2e4431713e3bdfbbace8` for `968f7b9` and `edce26168b0c3f94c5ec3e6b4c9958600fa0e1ab` for `2dca6fa`, the values in the table above. Both are ancestors of `origin/main` (`merge-base --is-ancestor`). In this repository `git symbolic-ref refs/remotes/origin/HEAD` gives `refs/remotes/origin/master`, and `origin/master` and `master` are both `5a8b14691`.

**Reason:** this record's title and its cause A describe the activate race, and the race is fixed and shipped. Cause B has a different owner (the worktree creator, not the hook) and a different candidate fix. If it stayed in this file, a record whose own subject is closed would be kept open.

**Cost if wrong:** if the bootstrap still tells a worktree subagent to `activate` on some profile (the unexplained 2026-10-29 observation), parallel subagents race again, and no open record reports it.

**Reopen trigger:** a subagent whose cwd is a linked worktree receives the `activate` bootstrap text, or a write whose `workspace=` pin resolves to its own worktree root is denied by `worktree-write-guard.mjs`.

**Not run:** the candidate fix for cause B, `git remote set-head origin experiments`, needs the operator. See bug `892d22784432cf8b`.

## Fix provenance

- **SHA:** `claude-plugins:968f7b9cf88a435af984697ca5252bd5d96423b8` (`origin/main`)
- **patch-id:** `d122a6a45c035ecf08eb2e4431713e3bdfbbace8`
- **SHA:** `claude-plugins:2dca6faef2040ea58960b58ef64c0f7764828d68` (`origin/main`)
- **patch-id:** `edce26168b0c3f94c5ec3e6b4c9958600fa0e1ab`

## References

- `docs/issues/archive/2026-09-01-workspace-activation-is-process-wide-and-a-subagent-can-flip-it.md`
- `docs/issues/archive/2026-09-24-residual-subagent-activate-displacing-home-default.md`
- `docs/boxes/knowledge/adr/2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id.md`

## Relations

**Related:** [[2026-11-03-agent-worktrees-are-cut-from-origin-head-not-experiments]]
