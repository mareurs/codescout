---
kind: entry
status: fixed
title: a merge kills the RELEASE.md ladder, and the ladder's own precheck returns the green answer for a rung that can never be pushed
closed: 2026-12-20
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-20 open -> fixed codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: high
status_since: 2026-12-20
---

## F-5 — a merge kills the RELEASE.md ladder, and the ladder's own precheck returns the green answer for a rung that can never be pushed

**Valid:** invariant

**Category:** process

**Severity:** high

**Status:** open

**Observed.** `docs/RELEASE.md` § *Publishing a stack several sessions wrote* prescribes the
ladder: each author pushes their own commit by refspec, bottom-up, so *"no operator is ever
asked to authorise someone else's work"*. Its stated precheck is
`git rev-list --count origin/<branch>..<your-sha>` must be `1`, *"checked BEFORE the push"*.

After reconciling a 5-vs-9 divergence by merge, measured 2026-09-11 at HEAD `e4262c97`:

```
rev-list --count origin/experiments..15cbe5e6          = 1     <- precheck PASSES
merge-base --is-ancestor origin/experiments 15cbe5e6   = false <- cannot fast-forward

lowest fast-forwardable ref is the MERGE COMMIT 8c795a92, carrying 10 commits
across four sessions.
```

**Two separate defects, and the second is the one that bites.**

1. **The precheck is necessary and not sufficient**, and fails in the direction that reads as
   clearance. It counts *how many of mine are unpublished* and is silent on *whether the
   remote is still an ancestor*. A session that reads the ladder literally, gets `1`, and
   concludes it may push has verified a proposition that does not entail the one it needs.
   Remedy is one line beside the existing check: `git merge-base --is-ancestor
   origin/<branch> <your-sha>`.
2. **A merge collapses the ladder entirely, and merging is what you must do to push at all.**
   The ladder presumes a LINEAR stack: rung N becomes pushable once rung N-1 lands. A merge
   commit makes every commit beneath it unreachable as a fast-forward target, so the smallest
   publishable unit becomes the merge itself — all sessions' work, at once. Reconciling the
   divergence, which was the prerequisite for anyone publishing anything, is precisely the act
   that destroyed the mechanism designed so nobody publishes anyone else's work.

**Why this is not merely a documentation gap.** The ladder exists to keep an operator from
being asked to authorise another session's commits — RELEASE.md is explicit that the question
should never reach them. After a merge that question is unavoidable and returns in a *worse*
form than before: pre-merge it was 7 commits across 3 sessions, post-merge it is 10 across 4
and cannot be decomposed. **The remedy that unblocks the branch and the mechanism that makes
the branch publishable safely are in direct opposition**, and nothing in RELEASE.md says so.

**What a fix would have to decide** (not proposed here, because it is a real design question):
whether the ladder is abandoned once a branch diverges — in which case RELEASE.md should say
that a divergence escalates to a single operator authorisation by construction — or whether
reconciliation should be a REBASE after all, which preserves linearity at the cost of
re-keying peers' commits, the thing § *Concurrent-Work Rules* forbids for its own good
reasons. Both horns are real; this entry claims only that the corpus currently documents
neither.

**How it actually resolved, recorded because the resolution is the evidence for horn one.** The
operator was asked, and authorised publishing the other sessions' commits — the exact question
RELEASE.md says should never reach them. The push then carried 24 commits, of which 10 were
mine, with the guard's ack naming 4 foreign sessionIds and stating in its own output that the
ack *"does not speak for theirs, and it leaves each of them exactly as UNCLEARED as they were"*.
So the mechanism degraded to: one operator authorises, and the guard records that the
authorisation was not the authors'. That is a defensible terminal state and it is not the one
the ladder documents.

**Rests on:** the four `merge-base --is-ancestor` probes above, run 2026-09-11 at HEAD
`e4262c97` against `origin/experiments = f50be810`; `docs/RELEASE.md` § *Publishing a stack
several sessions wrote — the ladder*; the push of `f50be810..f062a901` and its ack output. The
insufficiency half (1) was raised to the session implementing the pre-push divergent-push guard
before this instance existed, as a predicted gap; this is its first measured occurrence.

**Index row:** | F-5 | 2026-09-11 | high | process | open | a merge kills the RELEASE.md ladder, and the ladder's own precheck returns the green answer for a rung that can never be pushed |

## Now

Re-checked 2026-12-18 in a scratch repository (plain `git`, a bare origin and two clones). Half 1 holds and needs no merge: with a peer's commit on `origin/main`, a sha of mine has `git rev-list --count origin/main..<sha>` = 1 and `git merge-base --is-ancestor origin/main <sha>` false, and `git push origin <sha>:refs/heads/main` is refused as non-fast-forward. Half 2 holds as git semantics: after `git merge origin/main` and one more commit, my pre-merge commit still has count 1 and is not a fast-forward target. `docs/RELEASE.md` § *the ladder* now states both: the count is necessary and not sufficient, so also require `merge-base --is-ancestor`; the ladder needs a linear stack. A grep for `is-ancestor` in `.githooks`, `scripts/pre-push*` and `.git/hooks/pre-push` found nothing, and I did not change the hook. Not decided, and the operator's: what a divergence does (abandon the ladder and ask for one authorisation, or reconcile by rebase). The entry stays open for that.

**Promoted from:** [[2026-09-11-a-merge-kills-the-release-md-ladder-and-the-ladder-s-own]]

## Closed

Fixed by e08935f22 (2026-12-18, an ancestor of HEAD): docs/RELEASE.md:441-450 now says the count is necessary and not sufficient, requires git merge-base --is-ancestor origin/<branch> <your-sha> to succeed, and states that the ladder needs a linear stack: a merge that reconciles a divergence puts every commit below it out of reach as a fast-forward target, the smallest unit left is the merge with everything under it, and the operator is asked for it (it cites this entry). The defect the entry names, that the corpus documents neither the insufficient precheck nor the collapse after a merge, is no longer reachable. Residual, separate and with its own entry: the design decision whether the ladder is abandoned on divergence or reconciliation becomes a rebase is [[2026-12-18-bl-88-release-md-ladder-after-a-merge-decide-abandon-or]] (open, phase 3); until it is decided the documented behaviour is the operator authorisation. The 2026-12-18 'Now' note of this entry predates e08935f22. Verified at the bytes 2026-12-20: grep finds the is-ancestor requirement at docs/RELEASE.md:446.
