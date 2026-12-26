---
kind: entry
status: done
title: 'report-poc recon box: bring it to the current reconnaissance template so `recon lessons` works (113 frictions, 0 lessons)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: residual
log:
- '2026-12-13 open created codescout:e675389b-a59d-4cfa-ad5c-0a1c2e5c43c1'
- '2026-12-14 open -> done codescout:e675389b-a59d-4cfa-ad5c-0a1c2e5c43c1'
status_since: 2026-12-14
topics:
- recon
---

**What is open:** The recon box of the repository report-poc cannot print its lessons, so the largest set of recon findings on this machine has no way to become rules.

**Measured 2026-12-13 (read-only, from the codescout checkout):**

- The box is `docs/boxes/codescout/recon` in report-poc: 116 entries, of which 113 `friction` (111 open), 3 `win`, 0 `lesson`.
- Its `readme.md` declares the kinds `friction`, `win` and `residual`. It has no kind `lesson`, and the box has no `scripts/` folder.
- `codescout box --project <report-poc> recon lessons` answers `NOT DONE — box codescout/recon has no verb "lessons"; its verbs: none`.
- 97 of the 116 entries have the old shape: the lesson is the title, and the body has no `**Worth keeping:**` line.
- The current template is `claude-plugins/codescout-companion/skills/reconnaissance/recon-box/` (`readme.md`, `scripts/check.py`, `scripts/lessons.py`). The recon boxes of codescout, external consumer and claude-plugins have it.
- One report-poc friction of 2026-12-12 records the cost: the lessons were not read before a dispatch, because the verb was refused.

**To do, in report-poc (another repository: it needs the operator's go in a session of that repository):**

1. Bring `readme.md` of the box to the current template: add the kind `lesson` and the two verbs. Keep the kind `residual` if entries use it.
2. Copy `scripts/check.py` and `scripts/lessons.py` from the template. Run `codescout box recon check`, then `codescout box recon lessons`.
3. Do not rewrite the 97 old entries. Read them once and file a `lesson` for each rule that recurs. Candidate classes seen in the titles: an absence claim after a narrow search; a brief that sends a reader into code and does not name the ref (one case read a tree 113 commits behind `dev`); a green result that cannot fail; a box entry read as current state.
4. A rule that does not depend on the repository goes to the skill's `references/seam-classes.md` with `promote --to-file`, not to a new store.

**Done when:** `codescout box --project <report-poc> recon lessons` prints lessons or `nothing to apply`, and `recon check` is clean.

**Not checked:** whether the box-template update has a supported command (`box migrate` or `box new` over an existing box), or is a manual copy. The bodies of the 97 old entries were not read, only their titles.

**Context:** the cross-repository comparison of the four recon boxes, done on 2026-12-13 after the amendment to [[2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a]]. The same session changed `codescout box find` so that a text of several words that no entry holds is searched by word.

**Progress 2026-12-14 (steps 1 and 2 done, steps 3 and 4 open):** The template is in report-poc at commit `f66cd0cd` on the local branch `chore/recon-box-lessons`, in the worktree `client/report-poc-recon-lessons` (made from the local `dev` at `8a9cbf51`; not pushed, no merge request). It copies `readme.md`, `scripts/check.py`, `scripts/lessons.py` and the two tests from the codescout recon box, which equal the skill template. No entry changed. There is no supported update command: `box migrate` moves old trackers, and `box new` makes a new collection, so this was a manual copy. Result in the worktree: `recon check` has no findings (one note about `/tmp/` paths in one old entry) and `recon lessons` prints `nothing to apply: no open lessons in codescout/recon`. Open: read the 97 old entries and file the lessons (step 3), then promote the repository-independent rules (step 4). The branch must reach `dev` by the way report-poc merges its work.

**Progress 2026-12-14, step 3 done:** Nine `lesson` entries are filed in the worktree box (commits `b72b664d` to `8ae9d6c4`, same branch `chore/recon-box-lessons`). Topics: refs, absence, residual count, test gate, test deletion and mutation assert, fixtures from the producer, zero-count versus table, carried state, deployed probe. `recon check` has no findings, and `recon lessons` prints the nine. The 97 old entries are unchanged. Several rules already stand in the skill (`seam-classes.md`: a search that finds nothing, a green result certifies the executed path, a check that cannot fail). Open: step 4, which writes to claude-plugins (`seam-classes.md`) and so needs the operator's go. Candidates not yet in the skill: name the ref and compare it with `dev`; count the residual; a mutation script asserts its target.

## Closed

Done 2026-12-14. In the report-poc worktree `client/report-poc-recon-lessons` (branch `chore/recon-box-lessons`, from the local `dev` at `8a9cbf51`): the template (`f66cd0cd`), nine lessons (`b72b664d` to `8ae9d6c4`), and the close of three of them as promoted (`c7f904c8`). `recon check` has no findings; `recon lessons` prints six open lessons. The three repository-independent rules went to `seam-classes.md` in claude-plugins at `3e9eb506`. Open outside this task: the branch is not pushed and not merged into `dev`; report-poc merges it by its own process. The 97 old entries are unchanged.
