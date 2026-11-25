---
kind: entry
status: open
title: 'A local box: the box structure outside git, with a local git repository as its audit'
created: 2026-11-22
entry_kind: idea
log:
- '2026-11-22 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
source: conversation 2026-11-22, session 71d13fb6 (operator chose option A, then approach A1)
status_since: 2026-11-22
when: later
---

**Rests on:** [[2026-11-21-box-lifetimes-templates-promotion-design]], [[2026-11-22-box-batched-commits-design]]

## Why

The need is not privacy. It is to avoid commits while keeping the box structure: the readme schema, the verbs, `[[key]]` citations and the status rules. A commit costs the agent turns: `git commit`, a hook refusal, a race with a peer's `HEAD`, a peer's files swept in through the shared index. Evidence from the batched-commits spec (measured at `experiments` `236df6972`): 1070 commits in 7 days, 100 of them single-entry box commits.

The operator's answers (2026-11-22):

- An entry outlives its session and stays outside git for later sessions (option A). It does not die with the session (the scratch box) and does not reach git in bulk (batched commits).
- Build approach A1 (below).

## What exists today

- The session scratch box (lifetimes spec, decision D1): outside every checkout, one session, removed at its end, no history. Not built: on 2026-11-22 no scratch-box code was found in `src/`.
- `commit: new-entries` (built) and `commit: batched` (designed, `2026-11-22-box-batched-commits-design`) in the readme. Both commit into the main repository.
- `load_collection(root, key)` takes any root. The lifetimes spec says a box under a second root loads with no loader change. Not run.
- GitHub has no read permission per branch, and custom refs (`refs/notes/*`, an orphan branch) are readable by every reader. Not relevant here, because privacy is not the goal.

## What is missing

A box that keeps its entries across sessions, outside git, with a history of every write, and that costs the agent no commit and no turn.

## Approach A1 (chosen)

- A box lives at `<local root>/<repo>/docs/trackers/<lifecycle>/<key>/`: the same layout as in a checkout, so the verbs and the schema work unchanged.
- The local root is its own small git repository. A new readme value `commit: local` makes each write commit there, with a `Session-Id` trailer. The audit is `git log` in that repository.
- The main repository gets no commit, no hook run, no shared-index sweep and no `HEAD` race.
- The session scratch box can later become a local box with a session lifetime: one mechanism, not two.

Rejected:

- A2, a local box with an append-only JSON log and no git: it keeps hashes, not old content, so it rebuilds part of git badly.
- A3, a git-ignored folder inside the checkout: one copy per worktree, `git clean -fdx` deletes it, rust-analyzer's watcher walks it; the lifetimes spec rejected files inside a checkout.
- A custom ref in the main repository written with plumbing: the entries are not files on disk, so `read_file`, `grep` and the box readers cannot see them.

Costs: the binary looks for a key in two roots; concurrent sessions need a lock on the local commit; a `[[key]]` in a git file cannot resolve to a local entry (the scratch box has the same limit); the derived index builds from a commit, so local boxes are not in `doc find` or semantic search, only in the box verbs.

## Plan outline (a proposal; seams not scouted)

1. Settle the local root: outside every checkout, and outside the four `~/.claude*` profiles so every profile sees it. Reuse the scratch box's resident-root convention if it fits. Verify that the write path works outside a project root (the lifetimes spec lists this as not verified).
2. `parse_commit` accepts `local`. An older binary refuses an unknown value and marks the collection failed (batched-commits spec); a local box is read only by the new binary, so check that no checkout box carries the value.
3. Two-root lookup for `codescout box <key>`: the checkout, then the local root. Refuse a key that exists in both.
4. Write verbs under `commit: local` (`add`, `now`, `edit`, `close`, and script verbs through `run_and_commit`): write the file, then commit in the local repository under a file lock, with the `Session-Id` trailer. The first write runs `git init`. No linked-worktree refusal, because the local root belongs to the repository, not to a checkout.
5. `promote --to <box in git>` (lifetimes spec D3) is the only way an entry enters the main repository.
6. Later: the scratch box as a local box with a session lifetime.

Tests that decide it:

- One write makes zero commits and no `git status` change in the main checkout, and one commit in the local repository.
- Two sessions that write at once both land, in two commits.
- `git log` in the local repository names the session of each write.
- A key that exists in both roots is refused by name.

## Open questions

- Repository identity for `<repo>` in the path: the main checkout path, the git common dir, or the remote URL. Worktrees of one repository must share one local root.
- Backup: whether the local repository ever pushes to a remote. Not needed for the stated goal.
- Which existing boxes switch to `commit: local`. None by default.
- How `commit: local` sits beside `commit: batched` if both are built: one readme key with three values.
