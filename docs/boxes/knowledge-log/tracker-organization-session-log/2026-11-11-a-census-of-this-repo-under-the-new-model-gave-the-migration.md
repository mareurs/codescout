---
kind: entry
status: done
title: A census of this repo under the new model gave the migration its worklist before any tool existed
closed: 2026-11-11
created: 2026-11-11
entry_kind: win
status_since: 2026-11-11
archived: 2026-12-01
---

## W-2 — A census of this repo under the new model gave the migration its worklist before any tool existed

**Valid:** dated 2026-11-11

**Observed:** 2026-11-11, building Plan L-A (the lifecycle core). Task 7 added an ignored test that walks `git ls-files '*.md'`, builds a `LifecycleTree` and prints counts. Run at tree `d5e6abc96e7a76df9a956b8b27321cc40096396c` on branch `feat/tracker-lifecycle-plan-a-20261111`: 0 collections, 0 entries, 1 placement problem, 81 flat `docs/trackers/*.md` files and 261 files in other `docs/trackers/` subfolders (343 documents in all under `docs/trackers/`).

**Pattern:** measure the repo under the new model with a throwaway test before any tool or migration depends on the model, and keep the test as an `#[ignore]`d census so the figure can be re-taken.

**Counterfactual:** the plan carried the estimate "about 76 legacy trackers"; the census counted 81 flat files plus 261 files in subfolders, so a migration sized from the estimate would have missed more than two thirds of the files. The one placement problem is the first temp tracker (`docs/trackers/temp/artifact-identity-refactor.md`): a loose file in `temp/`, outside any collection folder, which the model refuses. Without the census it would have surfaced at migration time, after the design was frozen.

**Confirming data points:** the same census shape found the identity session's figures (45 invalid keys and 37 duplicate-key groups over 2704 documents), so both migrations are sized from measurement; the final whole-branch review found that the lifecycle checks did not report a loose file in `temp/`, which the census had already shown as the only misplaced file.

**Impact:** med

**Promote-when:** the migration command (plan L-E) exists and reuses the census as its dry run.

**Status:** validated

**Rests on:** a design is checked against the real corpus before tools are built on it.

---

**Index row:** | W-2 | 2026-11-11 | med | measure the repo under the new model with an ignored census test before building tools on it | a migration sized from the estimate of about 76 trackers would have missed 81 flat files plus 261 in subfolders, and the loose temp tracker would surface only at migration time | validated |
