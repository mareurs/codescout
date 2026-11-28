# Final fix wave: report

Worktree `/home/marius/work/claude/codescout/.worktrees/self-contained-box-20261127`, branch `feat/self-contained-box-20261127`, base f9eb90f06.

Commits:
- `21fd4c378` fix(boxes): tool caches at the old verb place lock nothing; a collection check reports the box scripts that never run (C1 + I1: names.rs, mod.rs, migrate.rs, check.rs, tests/cli_box.rs, .codescout/harness.md)
- `cab1fa3c6` docs: end keeps the verb in scripts/; live entries cite the verbs at their new place (I2 + I3)

C1 and I1 share one commit: both add tests to `tests/cli_box.rs`, and a pathspec commit cannot split one file. Every commit guard passed. `Cargo.lock` was modified in the worktree before this wave started. It is not mine and I did not commit it.

## C1 / R18: one rule for "regenerable tool cache"

**What changed**
- `src/cli/boxes/names.rs`, next to `OLD_SCRIPTS_DIR`:
  - `pub const TOOL_CACHES: [&str; 4] = ["__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache"];`
  - `pub fn is_tool_cache(rel: &str, tracked_below: impl FnOnce(&str) -> bool) -> bool`. It returns true when the last part of the folder's name is in `TOOL_CACHES` and `!tracked_below(rel)`. The tracked check runs only for a folder with a cache name.
  - Unit test `a_tool_cache_is_a_folder_of_a_cache_name_with_no_tracked_file_below`.
- `src/cli/boxes/mod.rs`:
  - The gate `old_verb_place` now skips a folder when `names::is_tool_cache(&path, |d| tracked_below(root, d))` is true. Before, it skipped only `__pycache__`.
  - New `fn tracked_below(root: &Path, rel: &str) -> bool`. It runs `git ls-files -- :(literal)<rel>` through `open::git`. Outside a repository nothing counts as tracked. So git runs only when a folder with a cache name exists at the old place.
  - The unit test `the_old_verb_place_lists_its_files_sorted_and_leaves_bytecode_out` is extended to cover `.pytest_cache`, `.mypy_cache` and `.ruff_cache`.
- `src/cli/boxes/migrate.rs`:
  - The `CACHE_DIR` constant is removed.
  - `holds_files` now calls `is_tool_cache(rel, |d| tracked_below(tracked, d))`. It feeds `Work.caches`, so `apply` stage 2 (`remove_dir_all` of each cache, on `--apply` only) now removes all four kinds. A dry run deletes nothing.
  - `nested_by_an_older_run` uses the same rule. Its `rm -r` hint now lists the actual cache folders.
  - The render line now reads `, with its N cache folder(s)`. `MIGRATE_USAGE` and the module doc name the four caches.
- Any other site that decides whether a folder holds files: inside migrate there is none other. `prepare` (the "a verb folder of nothing but caches" skip) and `old_scripts` both go through `holds_files`. The by-hand listing filters through `work.caches`.

**Tests**: all end-to-end in `tests/cli_box.rs`. The fixture `verbs_moved_with_caches_left()` is `boxes_layout_repo` after `migrate --apply` and its commit line, with `LEFT_CACHES` put back at the old place:
- `quality/bugs/__pycache__/*.pyc`
- `quality/bugs/.pytest_cache/{.gitignore ("*"), v/cache/nodeids}`
- `.ruff_cache/CACHEDIR.TAG`
- `tests/.mypy_cache/x.json`

The four tests:
1. `tool_caches_left_at_the_old_verb_place_lock_no_box_command`, for (1) and (4):
   - `box` and `box quality/bugs list` exit 0 with no refusal, and `quality/bugs dupes` runs.
   - The migrate dry run has no `verbs` or `problem` line, and prints `remove .codescout/box/scripts once the verbs moved, with its 4 cache folder(s)`.
   - The tree bytes are unchanged and every cache file still exists.
   - `--apply` removes the old tree.
2. `a_real_file_beside_the_caches_is_moved_and_the_caches_go_with_the_old_tree`, for (2) and (4):
   - The fixture adds an untracked `.codescout/box/scripts/local.py`.
   - The gate exits 2 with the exact refusal `found 1 file(s) ..., the first .codescout/box/scripts/local.py`.
   - The dry run plans exactly `verbs .codescout/box/scripts/local.py -> docs/boxes/scripts/local.py`, has no problem, and every cache still exists.
   - `--apply` moves the file, leaves no cache anywhere and removes the old tree. The gate then clears with exit 0.
3. `a_tracked_file_in_a_folder_named_like_a_cache_is_counted`, for (3):
   - A tracked `.codescout/box/scripts/tests/.pytest_cache/keep.txt` is refused by the gate, which names that file.
   - Migrate plans `verbs .codescout/box/scripts/tests -> docs/boxes/scripts/tests`, and the remove line names no caches.

**RED / GREEN**
- With all of src reverted (`git checkout -- names.rs mod.rs migrate.rs`), tests 1 and 2 FAIL at the gate:
  - test 1: `found 4 file(s) at the old place, the first .codescout/box/scripts/.ruff_cache/CACHEDIR.TAG`
  - test 2: `found 5 file(s) ...` instead of the 1 expected
  - test 3 passes (expected: it guards against a rule that is too wide).
- With only migrate.rs reverted and the gate fix kept, tests 1 and 2 FAIL in the dry run with the reviewer's exact problems:
  - `docs/boxes/quality/bugs/scripts exists; .codescout/box/scripts/quality/bugs cannot move there`
  - `docs/boxes/scripts/tests exists; .codescout/box/scripts/tests cannot move there`
  - `.codescout/box/scripts/.ruff_cache holds 1 file(s) outside a collection folder ...`
- Mutation of `is_tool_cache` to ignore tracked files (`&& (true || !tracked_below(rel))`): test 3 FAILS at tests/cli_box.rs:12118.
- After the fix is restored, all three PASS, along with the 6 existing old-place and link tests (9/9).

## I1 / R19: a collection check reports the box's shadowed scripts

**What changed**
- `src/cli/boxes/check.rs`:
  - New field `Findings.box_shadowed: Vec<String>`, filled with `names::box_shadowed(root, &loaded.address.box_key)`. It is counted in `is_empty`.
  - Text: under the label `shadowed box scripts`, one line per file: `<file>: a box script with the name of a core verb is never run (a check.py runs only from the scripts/ folder of a collection); give it another name`.
  - JSON: the key `box_shadowed`, in both the plain object and the root-check `own` object. I also fixed the indentation of the `hidden_by_box_verb` line in the root-check object.
  - The doc of `shadowed` now says "of the collection".
  - The pattern followed is `hidden_by_box_verb` as it stands in this tree.
- `.codescout/harness.md:29` now reads: "A core-named script in the `scripts/` folder of a box, `check.py` too, is never run, and neither is a collection's script named after any other core verb. The open view lists the first as `shadowed box scripts, never run:` and the second as `shadowed scripts, never run:`, and `codescout box <box>/<collection> check` reports both." The two labels are the ones in open.rs:142 and open.rs:373.

**Test**: `a_collection_check_reports_a_core_named_box_script_that_never_runs` (tests/cli_box.rs). It uses box `q` with collection `q/a` and a box script `docs/boxes/q/scripts/check.py`:
- `q/a check` exits 1 and the script does not run.
- A line contains `docs/boxes/q/scripts/check.py: a box script with the name of a core verb is never run`.
- `--json` exits 1 with `box_shadowed == ["docs/boxes/q/scripts/check.py"]`.

**Mutation proof**
- Line dropped from the text list: FAIL at tests/cli_box.rs:919 (the line assertion).
- Field set to `Vec::new()`: FAIL at :917 (exit code).
- Restored: PASS.

## I2 / R20

`docs/conventions/sprint-box.md:17` now reads: "`end` also removes the state folder `.codescout/box/state/<box>/<collection>`; the verb stays in the collection's `scripts/`." This agrees with line 53, which says the git line stages nothing for the state folder.

## I3 / R21

`codescout box <c> edit` cannot set anchors: `box help edit` offers body `--old/--new`, declared fields, status and attach. So I edited both files directly.
- `docs/boxes/quality/bugs/2026-11-26-provenance-keeps-the-old-status-without-a-word-when-the-box.md` (status `landed`): the anchor is now `docs/boxes/quality/bugs/scripts/provenance.py sha256:24a6e2c9d6f749b6c33c958e42b17853b2b7239569417e78679d21f5cf301931`. That is the current hash of the file. It is re-anchored, as the doc of `gone_anchor_problems` says a rename is; the old hash was a8f3dd….
- `docs/boxes/quality/probes/2026-11-26-which-tool-calls-failed-in-a-session-and-which-box-verbs.md:23` (status `live`): the link now reads `[`docs/boxes/quality/frictions/scripts/recent.py`](../frictions/scripts/recent.py)`, and the target exists. Note that the stale link pointed at `quality/frictions/recent.py`, not provenance.py, so I repointed it to recent.py's new place.
- Other hits of `.codescout/box/scripts` under docs/boxes are all left as they are:
  - two in a `fixed` (terminal) bug
  - one in body prose of an `inbox` friction, in backticks, not a link
  - one in the body prose "Root cause" of the provenance bug, in backticks, not a link

None of these is a frontmatter anchor or a relative link.

The checks ran with the worktree binary built by with-slot (C1 and I1 code included), before and after the doc edit:
- BEFORE `quality/bugs check`: exit 1
  - problems (2): `merge-worktree-deletes-…: anchor src/librarian/tools/merge_worktree.rs is gone` and `provenance-keeps-…: anchor .codescout/box/scripts/quality/bugs/provenance.py is gone: file is missing`
  - readme over budget (2093 bytes)
- AFTER `quality/bugs check`: exit 1
  - problems (1): only the merge_worktree.rs anchor, which was there before and is not from this branch's change
  - the same readme over budget
- BEFORE and AFTER `quality/probes check`: identical, exit 1, readme over budget (2380 bytes) only.

No new problem appears, and one problem is gone.

## Test runs (all after the last code edit; docs edits came later and touch no test input)

- Unit tests of names, migrate, check and mod (`cli::boxes::{names,migrate,check,tests}`): 154 passed (60 check, 11 migrate, 18 names, 65 mod).
- `--test cli_box`: 320 passed, 0 failed.
- `python3 ./scripts/python-tests.py --lane light`: 2839 passed, 7 skipped, 578 subtests passed.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. With `--no-default-features`: clean.
- The whole package (`scripts/with-slot.sh cargo nextest run -p codescout --no-fail-fast`): 14468 passed, 71 skipped, 0 failed.
- rustfmt: the committed bytes passed the guard.

## Files changed

- src/cli/boxes/names.rs
- src/cli/boxes/mod.rs
- src/cli/boxes/migrate.rs
- src/cli/boxes/check.rs
- tests/cli_box.rs
- .codescout/harness.md
- docs/conventions/sprint-box.md
- docs/boxes/quality/bugs/2026-11-26-provenance-keeps-the-old-status-without-a-word-when-the-box.md
- docs/boxes/quality/probes/2026-11-26-which-tool-calls-failed-in-a-session-and-which-box-verbs.md

## Self-review

- **One rule, one place.** The name constant and `is_tool_cache` are in names.rs. Every caller that decides whether a folder at the old place holds files now uses it: the gate, migrate's `holds_files` (and through it `Work.caches` and the `--apply` removal) and `nested_by_an_older_run`. The tracked predicate is passed in. The gate asks git only for a folder with a cache name. Migrate uses the tracked set it already has.
- **Dry runs.** The dry run never deletes: cache removal happens only in `apply` stage 2, and test 1 and test 2 assert that the cache files survive a dry run.
- **Root ledger.** For a root-ledger check, `box_shadowed` reads `docs/boxes/runtime/scripts`, the same box key that `hidden_by_box_verb` already uses there.

## Concerns (not fixed, outside the rulings)

1. A real untracked leftover file inside a collection verb folder whose new `scripts/` already exists is still refused with `<to> exists; <from> cannot move there`. Migrate moves an old verb folder whole, not file by file. Test (2) therefore puts the leftover at the root (`local.py`), where the plan can move it. Caches alone no longer cause this problem. The gate refusal still names no manual exit such as `rm -rf`.
2. `src/cli/boxes/root.rs::holds_only_cache` belongs to the older `.codescout/scripts` layout. It still knows only `__pycache__` and `*.pyc`/`*.pyo`. It was not changed because it is a different gate with a different layout, but the same merge-leaves-ignored-caches problem applies to it.
3. The `mod.rs` module doc (lines 24-26) still says the open view lists core-named scripts as `shadowed scripts, never run:` without the box label. This is a docstring and was deferred by the brief.
4. Possibly stale, not touched: `docs/conventions/sprint-box.md:55` ("A copy that git does not hold … stays: `end` cannot restore it"), and the body prose "Root cause" of the provenance bug, which still names the old path.
5. The I3 re-anchor uses the current hash of provenance.py, not the hash recorded when the bug was filed. If the reviewer wants the historical hash kept, it is a one-line change.

## Follow-up (b) / R23: a verb folder whose place exists names what it still holds and the way out

Commit `ef2c046f3` fix(migrate): a verb folder whose place exists names what it still holds and the way out. It touches `src/cli/boxes/migrate.rs` and `tests/cli_box.rs`, and every commit guard passed.

**What changed**

There is a new function in `src/cli/boxes/migrate.rs`: `fn taken_place(root: &Path, from: &str, to: &str, tracked: &BTreeSet<String>) -> String`. It is called from the `to_at.exists()` branch of `prepare`, which before pushed only `"{to} exists; {from} cannot move there"`. It adds no move planning.

The problem it builds depends on the source:
- **Not under `OLD_SCRIPTS_DIR`** (a state folder, for example): today's refusal, unchanged.
- **A file under `OLD_SCRIPTS_DIR`** (a root verb):
  - tracked: `…: git still tracks it; merge it into <to> by hand or remove it (git rm), then run codescout box migrate again`
  - untracked: `…: git does not track it; merge it into <to> by hand or remove it, then run …`
- **A folder under `OLD_SCRIPTS_DIR`**: a sorted walk lists the files below the folder. It skips each tool cache by the shared `names::is_tool_cache` rule. It then splits the files into tracked and untracked:
  - untracked only: `…: it still holds N file(s) git does not track, the first <f>; mv each into <to>/ (or remove it), then run codescout box migrate again`
  - tracked only: `…: git still tracks <f> there` (for several files: `N file(s) there, the first <f>`) `; git rm or git mv each into <to>/, then run …`
  - both: one line with both clauses and `move each into <to>/ (mv, or git mv for a tracked one) or remove it, then run …`
  - neither (an unreadable folder or a non-UTF-8 name): `…; move what it holds into <to>/ by hand, then run …`

**Tests**
1. `an_untracked_file_left_in_an_old_verb_folder_whose_place_exists_names_the_mv` (tests/cli_box.rs):
   - Fixture: `verbs_moved_with_caches_left()` (tracked verbs already at `docs/boxes/quality/bugs/scripts/`, `.pytest_cache` and `__pycache__` left in the old `quality/bugs/`) plus an untracked `quality/bugs/my_draft.py`.
   - The gate refuses and names my_draft.py.
   - The dry run has exactly one problem, the exact `mv` line.
   - `--apply` exits 2 with the same problem and the tree bytes are unchanged.
   - After `rename` of my_draft.py into `docs/boxes/quality/bugs/scripts/`:
     - The gate clears with exit 0; the caches do not count.
     - The dry run has no problem and no verb line.
     - `--apply` exits 0.
     - A rerun ends with `nothing to migrate`.
2. `a_tracked_file_left_in_an_old_verb_folder_whose_place_exists_names_git`: a committed `quality/bugs/dupes.py` left at the old folder gives exactly `…: git still tracks .codescout/box/scripts/quality/bugs/dupes.py there; git rm or git mv each into docs/boxes/quality/bugs/scripts/, then run codescout box migrate again`.
3. Regression:
   - One pin was updated: the unit test `a_verb_whose_place_is_taken_or_whose_collection_is_gone_is_a_problem` (src/cli/boxes/migrate.rs) pinned the old wording for its two messages. It now pins the "both" form (draft.py untracked, then find.py and tests/test_find.py tracked) and the tracked root verb form (measure.py).
   - `a_destination_that_already_exists_refuses_before_anything_moves` (tests/cli_box.rs) checks only `contains("docs/boxes/quality/bugs/scripts exists")`. It is unchanged and passes.

**RED / GREEN**
- With the call reverted to the old `format!`, all three tests FAIL with left/right diffs. Each left side is the bare `… cannot move there`.
- Mutation: with the cache skip in the walk replaced by `if true`, both e2e tests FAIL.
- Restored: all PASS.

**Covering runs** (after the last edit, all through `scripts/with-slot.sh` except the Python lane):
- `cargo nextest run -p codescout --no-fail-fast --lib -E 'test(/boxes::(names|migrate|check)::/) | test(/^cli::boxes::tests::/)'`: 154 tests run, 154 passed.
- `cargo nextest run -p codescout --no-fail-fast --test cli_box`: 322 tests run, 322 passed.
- `python3 ./scripts/python-tests.py --lane light`: 2839 passed, 7 skipped, 578 subtests passed.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. With `--no-default-features`: clean.
- `cargo nextest run -p codescout --no-fail-fast`: 14470 tests run, 14470 passed (1 slow), 71 skipped.

**Deviation from the brief.** After the user's `mv`, the brief expected migrate to "report nothing to do". The first dry run instead still plans `remove .codescout/box/scripts once the verbs moved, with its N cache folder(s)`. That is the existing, tested behavior: a folder of nothing but caches still has its removal to do. So the test asserts that this dry run has no problem and no verb line, then runs `--apply`, and only after that run does migrate print `nothing to migrate`.

**Concerns**
- In the tracked-only case with several files, the hint "git rm or git mv each into <to>/" is generic. When the same verb exists at both places, `git mv` would collide; the user must pick `git rm`.
- The problem names only the first file, as the sibling "loose files" problem does.
