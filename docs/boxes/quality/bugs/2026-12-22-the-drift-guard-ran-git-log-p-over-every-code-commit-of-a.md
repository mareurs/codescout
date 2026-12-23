---
kind: entry
status: fixed
title: the drift guard ran git log -p over every code commit of a long branch before it looked at the target, so a box write held write.lock 25+ min
closed: 2026-12-22
created: 2026-12-22
entry_kind: bug
log:
- '2026-12-22 open created codescout:0ce94214-127a-4c6c-942a-cb8e0be46caf'
- '2026-12-22 open -> landed codescout:0ce94214-127a-4c6c-942a-cb8e0be46caf'
- '2026-12-22 landed -> fixed codescout:0ce94214-127a-4c6c-942a-cb8e0be46caf'
severity: high
status_since: 2026-12-22
---

**What happens:** on a branch with many code commits past its merge-base with the target (experiments: 11,965 code commits past 5a8b14691; master has 0), every box command that commits ran the drift guard (`BranchGuard::spent` → `spent_commits` in `src/cli/boxes/guard.rs`). The guard read the patch of each of those commits (`git log -p … | git patch-id`) before it compared the two sides. One box write then took 25+ minutes and held `.codescout/write.lock` all that time. `box list` flushes and commits too, so read-like box commands hung, and codescout `edit_file` in linked worktrees was blocked behind the lock. Seen 2026-12-21/22: a `box quality/bugs edit` (22+ min) and a `box quality/frictions list` (27+ min), both stuck in a `git log -p` child.

**Cause:** `spent_commits` paired the patch-ids of both sides with no bound check first. A twin pairs with one commit of ours at most (`paired`), so a target with fewer code commits than the branch can never make the branch spent, and the patches were read for nothing.

**Fix:** 69238d1c1 (merged as 8c76cb10e). `spent_commits` now counts the code commits of both sides with `git rev-list --count --no-merges --full-history <range> -- <CODE>` (new `code_commits`) and returns "not spent" when the target has fewer. On experiments the two counts take 0.8 s and 0.007 s. Test: `a_branch_whose_one_code_commit_is_the_targets_one_code_commit_is_spent`; the mutation `<` → `<=` makes 8 guard tests fail. Released 2026-12-22 with `./scripts/rb.sh` at 92052cbe4.

**Left:** when both sides have many code commits (the target has as many as the branch, or more), every patch is still read. A session whose server runs the binary from before the release still has the slow guard until it runs `/mcp`.

**Introduced by:** the drift guard of merge 4ce530caa (box entries across branches).

**Related:** the friction [[2026-12-22-box-edit-status-hangs-for-15-minutes-while-an-unrelated-box]] is very likely this cause: its stuck writes ran on experiments with the old binary.

## Measurement 2026-12-23 (session f8aaf596)

The pre-fix cost, re-created from the code of `guard.rs` at `69238d1c1^` with plain `git` commands, read-only, on `experiments` with target `master` (merge-base `5a8b146917`, 11,995 code commits in `base..HEAD`):

- Step 1, the names of the files the code commits changed (`git log --no-merges --full-history --format= --name-only -z base..HEAD -- ':(top)' ':(exclude)docs/boxes'`): 1.5 s, 9,501 files.
- Step 2, the part `changes()` ran: `git log --no-merges --full-history --format='commit %H %ct' -p -U0 --inter-hunk-context=0 --full-index base..HEAD --stdin`, with `--` and the 9,501 files as `:(top,literal)<file>` lines on stdin, piped to `git patch-id --verbatim`: **not finished after 15 minutes**; `timeout 900` ended it (exit 124). So the 25+ minutes of the report are a lower bound here too; the real time was not measured.
- What makes it slow is not the patches: plain `git log -p --no-merges --full-history -300 HEAD -- src tests crates | git patch-id --stable` took 1.7 s for 300 commits. The cost is the long literal pathspec list with `--full-history` over the whole range.
- After the fix: the two `git rev-list --count --no-merges --full-history base..HEAD|master -- ':(top)' ':(exclude)docs/boxes'` take 1.07 s together (the branch side counts 11,995, master 0).

Not done: a box write with the pre-fix binary (it needs a build of `4ce530caa`), so the hold on `write.lock` is taken from the first report, not measured here. One run on one machine. The friction [[2026-12-22-box-edit-status-hangs-for-15-minutes-while-an-unrelated-box]] saw a `merge-dev` of another project at the same time; nothing here ties that to the hang.

## Fix provenance

- **SHA:** `69238d1c15170a5752bec2082ea9ca5f930f11d3` (`experiments`)
- **patch-id:** `5b2a8e1f1f37b275ef068621c4e06b3b6a7f561c`

## Closed

Fixed by 69238d1c1 (merged 8c76cb10e), released 2026-12-22 at 92052cbe4. Verified on the installed binary: a quality/bugs add on experiments committed in 4.75 s, where box writes had hung 22 to 27+ min.
