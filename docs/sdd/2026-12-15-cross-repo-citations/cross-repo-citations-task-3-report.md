# Task 3 report: find a checkout by its declared name

Status: DONE. Commit `37e3a080d feat(identity): find_named finds a checkout by its declared name` (branch feat/cross-repo-citations). Only `src/librarian/identity/checkouts.rs` changed.

## What I did

- Extracted the breadth-first walk of `scan_with` into private `walk_projects(roots, limits, expired, on_project: &mut dyn FnMut(&Path, &Path)) -> Walked`. `Walked { dirs_visited, bounded_by, unreadable }` is what `scan_with` needs. The walk dedups the roots itself (`sorted_roots`, also used by `scan_with` for `report.roots`).
- `Scan::note` and the walk share `raise_bound(slot, bound)` (the existing Depth < Dirs/Deadline rule, first of Dirs/Deadline stays).
- `Scan::visit_project`'s project-file check and git-root lookup moved to `project_git_root(dir, top) -> Result<Option<PathBuf>, (PathBuf, String)>`, shared by `visit_project` and `find_named`. Same checks, same unreadable entry.
- `scan_with` now calls `walk_projects` with `|dir, top| state.visit_project(dir, top)`, then merges `dirs_visited`, the bound (through `note`) and the unreadable entries into the report. All vectors are still sorted/deduped at the end.
- Added `pub struct NamedReport { found, bounded_by }` and `pub fn find_named(name, roots, limits)`: real clock (`Instant` vs `limits.deadline`), canonical `judged` set, `repo_name::read(git_root)`; an unreadable `repo.toml` or project file is skipped. No `scan`, `first_commits` or `inspect` call. `found` is sorted and deduped.

Bound-merge equivalence (checked by reasoning, the old tests agree): a walk bound of Dirs/Deadline is always the last event (the walk breaks), and a `judge` Deadline always precedes it, so the merged result equals the old in-place `note` order. Depth is the weakest bound, so its order does not matter.

## TDD evidence

Baseline before any change: `scripts/with-slot.sh cargo test --lib identity::checkouts` -> `test result: ok. 25 passed; 0 failed`.

RED (tests written, no implementation): `scripts/with-slot.sh cargo test --lib identity::checkouts::tests::find_named` -> `error[E0425]: cannot find type NamedReport in this scope`, `error[E0425]: cannot find function find_named in this scope`, `could not compile codescout (lib test) due to 2 previous errors`.

GREEN (after the refactor and `find_named`): `scripts/with-slot.sh cargo test --lib identity::checkouts` -> `test result: ok. 31 passed; 0 failed` (the 25 old tests unchanged, plus 6 new `find_named_*`). `rustfmt --check` on the file is clean; the commit hooks passed (rustfmt on committed bytes included).

## Tests added (in `mod tests`)

The four named by the plan, plus two:
- `find_named_returns_the_checkouts_that_declare_the_name`
- `find_named_judges_no_history` (two unrelated-history repos and a git-less project with the same name are all returned, no `this_git_root`)
- `find_named_respects_depth_and_deadline_bounds` (depth 2 misses a depth-4 checkout and says `Depth`; depth 4 finds it with no bound; zero deadline gives `Deadline`; `max_dirs: 1` gives `Dirs`)
- `find_named_does_not_follow_links_or_enter_hidden_folders` (hidden dir, `node_modules`, `target`, a loop symlink and an outside symlink)
- extra: `find_named_returns_a_git_root_once_for_several_projects_and_overlapping_roots`, `find_named_skips_a_repo_file_that_cannot_be_read`

## Self-review / concerns

- The only build warning is the pre-existing `Foreign::conn` dead_code from Task 1/2. `find_named` shows no dead_code warning in the test build because the tests use it; in a non-test build it warns until Task 4 uses it, as expected (no `#[allow]`).
- `find_named` does not exclude the calling repository (it has no `this_git_root`); Task 4/5 must handle the citing repository's own name (Review Focus 3).
- Doc comments state current behaviour only.
- Main checkout `git -C /home/marius/work/claude/codescout status --short` shows only the two untracked frictions files.

## Fix round 1

Commit: `fix(identity): find_named also finds a git root that declares the name without a project file`.

- Important: `find_named`'s callback now uses `named_candidate_root(dir, top)`: the git root of a `project.toml` folder (`project_git_root`, as before), or `dir` itself when `<dir>/.git` exists (file or directory) and `<dir>/.codescout/repo.toml` is a file. `scan` and `Scan::visit_project` are unchanged. Dedupe by canonical git root is unchanged.
- Test `find_named_finds_a_git_root_that_declares_the_name_without_a_project_file`: a fresh clone (`.git` dir, committed `repo.toml`, no `project.toml`) and a linked worktree of it (`.git` is a file) are found; a folder with `repo.toml` but no `.git` and no `project.toml` is not; `scan` over the same tree puts none of them in `same_repo`, `collisions` or `unverified`.
- Minor 2: test `a_missing_root_is_listed_as_unreadable_and_the_other_roots_are_still_scanned` (a `scan` with a missing root: `unreadable` holds exactly it, the other root is still scanned).
- Minor 3: the "not found, Depth" half of `find_named_respects_depth_and_deadline_bounds` now uses `ScanLimits::default()` (max_depth 3) with the target at depth 4.
- Command: `scripts/with-slot.sh cargo test --lib identity::checkouts` -> `test result: ok. 33 passed; 0 failed` (all 25 old tests unchanged).
- Mutations, each reverted (the tests can fail):
  - candidate rule limited to `project.toml` -> `find_named_finds_a_git_root_...` FAILED
  - `depth >= max_depth` changed to `>` -> `find_named_respects_depth_and_deadline_bounds` FAILED (2 failed, 31 passed with both mutations)
  - `state.report.unreadable.extend(walked.unreadable)` removed -> `a_missing_root_is_listed_as_unreadable_...` FAILED (1 failed, 32 passed)
- rustfmt `--check` clean. `git -C /home/marius/work/claude/codescout status --short` shows only the two untracked frictions files.
