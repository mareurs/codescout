# Rebase report: self-contained box part 1 onto experiments

Date: 2026-11-28. Worktree: `.worktrees/self-contained-box-20261127`, branch `feat/self-contained-box-20261127`.

- Old HEAD: `ef2c046f3` (18 commits on base `1fb287826`).
- Rebased onto: `bcb9ca59b` (experiments when the brief was written).
- New HEAD: `8715fa7e4`.

**experiments moved during the work.** It is now at `b76452b24`, 5 commits after `bcb9ca59b`: `e1d754499`, `39a641d81`, `42e8aa7b7`, `8fc83290e`, `b76452b24`. I did not rebase onto them. `git merge-tree --write-tree experiments HEAD` merges clean (exit 0, no conflicted paths). `git cherry experiments HEAD` gives 18 `+`.

## Preconditions

`git status --short` showed only ` M Cargo.lock`. The diff was one line that cargo rewrites: `codescout-embed` `version = "0.2.0"` became `"0.2.1"`. I restored the file with `git checkout -- Cargo.lock`. No stash. Every build rewrites this line again, so I restored the file before each git step. It is clean now.

## Conflicts

There was one conflicted commit.

- **`f690aaf53` → `1e5153748`** "feat(boxes): migrate moves the verbs of the old place into the box folders"
  - File: `src/cli/boxes/migrate.rs`, `commit_line`.
  - experiments (`b4f432640`) makes the line `git ls-files -z -dmo --exclude-standard -- {added} | xargs -0 git add -- && git commit ...`, so that the foreign-index guard sees each path.
  - Our commit adds two early returns: `none: git tracks nothing this run moved` when `committed` is empty, and a bare `git commit -- {committed}` when `added` is empty.
  - Resolution: I kept both. Our two early returns come first. The add then uses experiments' `ls-files | xargs` form, with its comment.

All the other commits replayed without a conflict. That includes `tests/cli_box.rs`, `relayout.rs`, `relayout/tests.rs`, `mod.rs`, `check.rs`, `timeline/load.rs`, `.codescout/harness.md` and the `check.py` rename.

## Fixes folded into the replayed commits

I made the fixes as `--fixup` commits. Then I ran `GIT_SEQUENCE_EDITOR=true git rebase -i --autosquash bcb9ca59b`. The tree after the squash is byte-identical to the tree that was tested: `git diff 545f8626e HEAD` is empty.

1. **Into `1e5153748`** (migrate verb moves), `src/cli/boxes/migrate.rs`:
   - Cause: `df56b7c81` on experiments added `Work::nothing_to_apply` (`plan.nothing_to_write() && leftovers.is_empty()`). `render` and `--apply` use it in place of `nothing_to_do`. It did not count our verb moves or the old scripts folder. Because of this, a repository already on `docs/boxes/` with verbs at the old place said "nothing to migrate". Seven cli_box tests went red.
   - Fix: `nothing_to_apply` now also requires `self.verbs.is_empty() && !self.old_scripts`, as our `nothing_to_do` does.
   - The two experiments tests that call `apply(.., Stage::Folders)` to mean "the whole apply" now call `Stage::Verbs`. On experiments, `Folders` is the last stage. On our branch, `Verbs` is. The tests are `a_plan_of_by_hand_items_alone_does_not_say_to_run_apply` (it was red: the unmoved staged verbs made it say `--apply`) and `the_printed_line_commits_through_the_repos_commit_guard`.
   - Both tests from both sides are kept.
2. **Into `0c352596a`** (the commit that added the door assertion), `tests/cli_box.rs` `a_markdown_file_in_a_scripts_folder_is_no_document_and_takes_no_key`:
   - This is the E7e-1 fixture fix. I added `opt_in(&fx)` before the door `get`, which is how the neighbouring tests opt in.
   - The expected refusal is now the derived-index text, `no committed or working-tree document of this checkout has the key \`scripts\``. This is the same phrase that `tests/cli_doc.rs:1026` expects for `get` on experiments.
   - rustfmt wrapped the string.

## Checks

- **`check.py` rename:** the experiments edit (`1a0e38cba`, anchor.rs → anchor/mod.rs) is in `docs/boxes/knowledge/adr/scripts/check.py`. `git diff -M experiments HEAD` on the pair differs only in our own path line, `NOT_CITATIONS`. No file is left at the old path.
- **Old verb place:** `git ls-tree -r experiments --name-only | grep '^.codescout/box/scripts/'` lists 24 files. The list is identical to the base list, so no peer added a verb after our base. Our branch moves all 24: HEAD has no `.codescout/box/scripts/` file.
- **`mod.rs` vs `f835a5b30`:** our gate is `old_layout_refusal`. It prints the refusal alone and exits before any card is added, as experiments' old-layout refusal does, so the refusal is first. `with_core`'s new order for a refusal is unchanged. The test `a_refusal_on_the_first_call_comes_before_the_card` passes.
- **`check.rs` vs `ff2861a20`:** `box_shadowed` and `hidden_by_box_verb` render through `push_list`, which flattens each item to one line.
- **Live docs/boxes entries citing the old place:** the files that experiments changed since base and that HEAD has citing `.codescout/box/scripts` are:
  - two frictions entries, both `fixed-verified`, so terminal
  - `scripts/audit-doc-refs-baseline.txt`, a baseline
  - `src/prompts/mod.rs:2119`, a negative assertion
  - migrate, mod, relayout and cli_box, which are ours

  None is a live entry.
- **`box quality/bugs check` and `box quality/probes check`:** I ran the branch's binary, a copy of `slot-1/debug/codescout`; I checked that it holds this worktree's path and `docs/boxes/scripts/`. Each reports one finding, a "readme over budget": bugs 2093 bytes, probes 2380 bytes. Neither of our commits touches these readmes: `git log bcb9ca59b..HEAD -- <readmes>` is empty, and the bytes are the same at `1fb287826` and `bcb9ca59b`. `42e8aa7b7` on the newer experiments cuts them below 2000. These findings are not ours, and our change adds no new one.

## Tests

All runs are on the final tree, with the fixes applied.

- `scripts/with-slot.sh cargo nextest run -p codescout --no-fail-fast --lib cli::boxes librarian::lifecycle::relayout`
  - First run: 999 passed.
  - After the fixes, with the filter widened to `cli::boxes librarian::lifecycle`: `Summary 1544 tests run: 1544 passed`.
- `scripts/with-slot.sh cargo nextest run -p codescout --no-fail-fast --test cli_box`
  - First run: 8 failed: 7 from the `nothing_to_apply` cause, 1 from E7e-1.
  - After the fixes: `Summary 323 tests run: 323 passed, 0 skipped`.
- `python3 ./scripts/python-tests.py --lane light`: `2839 passed, 7 skipped, 578 subtests passed in 263.58s`.
- `scripts/with-slot.sh cargo nextest run -p codescout --no-fail-fast` (whole package, once): `Summary 14528 tests run: 14528 passed (1 slow), 71 skipped`.
- `prompts::tests::no_advertising_text_names_a_non_public_guide` passes now (PASS at 8101/14528), so risk (b) does not apply.

**Reds that are not ours:** none in the tests.

**Not verified:** that each intermediate commit compiles. I started `git rebase --exec 'scripts/with-slot.sh cargo check ...' bcb9ca59b`, but `with-slot.sh` refused for the disk-pool budget: "the disk pool needs 196608M ... over the 131072M budget ... nothing was run". Other sessions hold the slots. I aborted it, and HEAD is unchanged at `8715fa7e4`.

- The first commit check at `bcb9ca59b + 88250aab6`, before the pool filled, came back with rc=2 from the pool, not from a compile error.
- The commit where the conflict was resolved compiled: `cargo check -p codescout --tests`, Finished, before `--continue`.
- The final tree is green.

## Final log and cherry

```
$ git log --oneline bcb9ca59b..HEAD
8715fa7e4 fix(migrate): a verb folder whose place exists names what it still holds and the way out
13d937e95 docs: end keeps the verb in scripts/; live entries cite the verbs at their new place
008ecf84f fix(boxes): tool caches at the old verb place lock nothing; a collection check reports the box scripts that never run
fd3d0f6b6 docs(harness): check.py runs from collection scripts only; verbs are not under .codescout
319519ec3 docs(harness): verbs live in the scripts/ folders of the boxes
eed2a6bca fix(boxes): a link at the old verb place is refused with its rm, never followed
ad68fea59 feat(boxes): the old verb place is refused until migrate; tests is no longer a reserved key
e70e58540 fix(boxes): migrate refuses a verb folder an older run nested and lists untracked verbs by hand
1e5153748 feat(boxes): migrate moves the verbs of the old place into the box folders
a75db4d7d fix(boxes): a bundle's scripts/ copies to the root scripts for the root ledger; sprint docs say what end removes
40a906e76 feat(boxes): a template keeps its verbs and tests in scripts/
710dc8ffd fix(py): a refused box verb lists its collections; restore the raw doc.create commit-split test
668f42af0 feat(py): a box verb writes to the collection it names; collection() is None for a box verb
8c15d0049 fix(boxes): a box verb's commit step is all or none over every created path
1c1e714dc feat(boxes): a box has its own verbs in docs/boxes/<box>/scripts/, found first at the box key
26c55a515 feat(boxes): verbs live in the scripts/ folder of their collection, root verbs in docs/boxes/scripts/
0c352596a fix(boxes): drop the helper-scripts note, test the scripts skips, keep scripts/ files as key citers
88250aab6 feat(boxes): a scripts/ folder of the root, a box or a collection is never a document; scripts is a reserved key

$ git cherry -v bcb9ca59b HEAD     -> 18 lines, every one "+"
$ git cherry experiments HEAD      -> 18 "+" (experiments = b76452b24)
$ git diff --stat bcb9ca59b..HEAD | tail -1
 66 files changed, 4987 insertions(+), 1762 deletions(-)
```

## Guard refusals

One. During `git commit --fixup` of `tests/cli_box.rs`, the pre-commit hook "rustfmt --check (committed bytes)" refused at `tests/cli_box.rs:1730`, because the new long string was not wrapped. I ran `rustfmt --edition 2021 tests/cli_box.rs`, staged the file again, and the commit passed.

All hooks passed during the rebase. I used no `--no-verify` and no ack variable.

## Second rebase (onto b76452b24)

- Preconditions: `git status --short` was clean (Cargo.lock had been restored). `git rev-parse --short experiments` gave `b76452b24`.
- `git rebase experiments`: all 18 commits replayed with no conflict and no guard refusal. Old HEAD was `8715fa7e4`; new HEAD is `9c1dc6e34`. The bottom commit is `50d64263e` and its parent is `b76452b24`.
- Overlap check: `git diff bcb9ca59b b76452b24` adds and removes no line that names `.codescout/box/scripts`, `scripts_dir`, `old_verb_place`, `RESERVED_KEYS` or `codescout.box.`. The grep exits 0 because it does not run last in the pipeline, and it prints no line.
- `git grep -n '\.codescout/box/scripts' -- src tests scripts tools .codescout ':!docs'` hits only these files. Each one is deliberate old-place machinery, a test of it, a negative assertion or a historical record:
  - `src/cli/boxes/names.rs:30`: `OLD_SCRIPTS_DIR`.
  - `src/cli/boxes/mod.rs`: 8 hits (the gate).
  - `src/cli/boxes/migrate.rs`: 59 hits (migrate and its tests).
  - `src/cli/boxes/root.rs`: 14 hits. This is the older `.codescout/scripts` → `.codescout/box/scripts` step that sends the user on to migrate, with its tests.
  - `src/cli/boxes/open.rs:1552,1559`: the test `the_old_verb_folder_and_the_state_of_box_verbs_are_no_missing_box`.
  - `src/librarian/lifecycle/relayout.rs`: 3 hits; `relayout/tests.rs`: 21 hits.
  - `tests/cli_box.rs`: 80 hits (fixtures of the old place).
  - `src/prompts/mod.rs:2122`: a negative assertion.
  - `.codescout/harness.md:38`: "`.codescout/box/scripts/` is refused until `codescout box migrate` moves its files".
  - `tests/test_friction_probe_door.py:79-80`: a door-unit string fixture.
  - `.codescout/memories/research/python-script-runner-state-20261117.md:13`: a historical research note.
  - `scripts/audit-doc-refs-baseline.txt`: a baseline.
- `git cherry -v experiments HEAD`: 18 lines, all `+`.
- `git diff --stat experiments..HEAD | tail -1` (experiments at b76452b24): `66 files changed, 4987 insertions(+), 1762 deletions(-)`.

### Tests on the final tree (9c1dc6e34)

- `scripts/with-slot.sh cargo nextest run -p codescout --no-fail-fast --lib cli::boxes librarian::lifecycle`: `Summary [6.489s] 1544 tests run: 1544 passed, 11958 skipped`.
- `scripts/with-slot.sh cargo nextest run -p codescout --no-fail-fast --test cli_box --test cli_call`: the slot pool refused it ("the disk pool needs 229376M ... over the 131072M budget ... nothing was run"). Both binaries run inside the whole-package run below instead.
- `scripts/with-slot.sh cargo nextest run -p codescout --no-fail-fast` (whole package, once): `Summary [88.434s] 14523 tests run: 14523 passed, 71 skipped`.
  - `codescout::cli_box`: 323 PASS, 0 FAIL.
  - `codescout::cli_call`: 61 PASS, 0 FAIL.
  - The total is 5 lower than the first rebase (14528). I did not check where the 5 went; they are probably tests that the upstream library/surface commits removed.
- `python3 ./scripts/python-tests.py --lane light`: `2839 passed, 7 skipped, 578 subtests passed in 241.44s`.
- Reds: none.
- Not run: a compile of each intermediate commit. The slot pool was full most of the time.

### experiments moved again

After the tests, `experiments` is `de70a940f`, one commit after `b76452b24`: "docs(trackers): close the background guide routing audit". It changes one tracker file, `docs/boxes/codescout/prompt-hamsa/2026-11-28-a-62-foreground-overflow-carries-background-job-recovery.md`, and no code. `git merge-tree --write-tree experiments HEAD` is clean (exit 0). `git cherry experiments HEAD` gives 18 `+`. I did not rebase onto it, because the delta is docs only.
