---
kind: entry
status: done
title: The foreign-index guard's remedy is a git no-op in exactly the case it is printed for
closed: 2026-10-01
created: 2026-09-15
entry_kind: friction
status_since: 2026-10-01
archived: 2026-11-30
---

## F-4 — The foreign-index guard's remedy is a git no-op in exactly the case it is printed for

**Valid:** dated 2026-09-15

**Observed:** 2026-09-15, in an isolated worktree with its **own** index and **no peer involvement at all** (verified: `git rev-parse --git-path index` resolved to `.git/worktrees/pr20-review/index`, and zero other sessions had that worktree as cwd). Staged four of my own files with `git add -A`, then committed. `pre-commit-foreign-index.sh` refused, listing three of the four under `theirs:` with cause *"blanket add — the staging command did not NAME these paths"*, and printing the remedy: **"Re-stage by explicit path and the bare commit passes."**

Ran exactly that — `git add` naming all four paths. **The refusal was identical.** Re-staging changed nothing.

**Mechanism, read rather than inferred:** `scripts/post-index-change-stage-log.sh`'s own header states that ownership is keyed on the pair *(staged blob, path)*, so *"a later index write that does not change the content … introduces no new pair and reassigns nothing."* A blanket add stamps `-` deliberately (`names_path` refuses directory/`-A` forms on purpose — claiming a subtree would hand a session its peers' files). So after a blanket add the rows are unowned, and the one action the guard names to reclaim them is, by the recorder's own design, a git no-op.

**Only `git reset` clears it** — and the same guard's text says *"Do NOT `git checkout` or `git stash`"*, with the surrounding sequence warning that `git reset` on a shared checkout takes a peer's work out of the index. Correct advice for the shared index; in a private worktree it is the sole route, and nothing distinguishes the two cases for the reader.

**Not a rediscovery, and the distinction is the point.** `docs/issues/archive/2026-09-02-a-refused-pathspec-commit-stamps-your-own-content-unowned.md` names this mechanism verbatim — *"they cannot reclaim them, because re-`git add`ing byte-identical content is not an index write, so `post-index-change` never fires"* — and is `status: fixed` (`cd1b138e`, patch-id `c374900d02eb47a131fc18c5e802e321ebf3dca4`). But that fix closed the **temp-index** route: the recorder now exits early when `GIT_INDEX_FILE` is not the shared index. The **blanket-add** route still produces `-` rows by design and reaches the identical unreclaimable state. A residual of a fixed bug via a second route, not a re-file.

**Class:** this is a REMEDY-TEXT defect, which CLAUDE.md § *Testing Discipline* names as untested by construction — every assertion is about *who is refused*, none about *where the refusal sends you*. The predicate here is right (a blanket add genuinely is the capture case). The remedy names an action that cannot produce the state it promises. The shape test would pass: the message names an addressee and an action.

**Cost:** two refused commits and a full re-stage cycle. Low in isolation; the concern is that a session reading the remedy and seeing it fail has no reason to suspect the remedy rather than themselves, and `--no-verify` is one keystroke away and explicitly the wrong habit.

**Status:** fixed-verified 2026-10-01 by `32ced364f1509e4b22063223059fb96c96509221` (patch-id `1b7e4b083b6e093e1530621781159791e25f3490`); bug file `docs/issues/archive/2026-09-24-the-foreign-index-guards-re-stage-remedy-is-a-no-op-for-an-already-staged-blob.md`. The remedy text now says why a plain re-add records nothing and gives the unstage-then-add step, limited to paths the reader wrote; one rule covers the shared and private index instead of the branch proposed here.

**Index row:** | F-4 | 2026-09-15 | med | shared-checkout | fixed-verified | The foreign-index guard's remedy ("re-stage by explicit path") is a git no-op after a blanket add, and only the action it warns against clears it |
