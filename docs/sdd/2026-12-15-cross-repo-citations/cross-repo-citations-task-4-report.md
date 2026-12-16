# Task 4 report: from a repository name to a verdict

Status: DONE_WITH_CONCERNS (concern 1 can change what Task 5 reports; see Concerns).

Commit: `da8d9b046 feat(derived): foreign::resolve_repo and judge turn a repo name into a verdict`
(branch `feat/cross-repo-citations`; not pushed).

## What I did

- `src/tools/onboarding.rs`: `scan_roots_for` is now `pub(crate)`. Nothing else changed.
- `src/librarian/derived/foreign.rs`:
  - `locate` / private `locate_within(.., limits) -> (Vec<PathBuf>, bool /*exhaustive*/)`.
    Umbrella members come first, in `workspace.toml` order. The umbrella name is from
    `current_project::resolve(this_root, ws)`. Each member is canonicalized (a member that does
    not exist is skipped), then mapped to `lookup_git_root`, then to its main checkout through
    `linked_checkout`, and then `repo_name::read` runs (an `Err` or `None` is skipped). Next come
    the `find_named` results over `scan_roots_for(<main checkout of this_root, or this_root>, Some(ws))`,
    each canonicalized and mapped to its main checkout. Duplicates are removed in order. The
    canonical `this_root` and its main checkout are never returned (ruling 1). Exhaustive means
    `bounded_by.is_none()`.
  - `Resolved { Served { root, index }, NotServed(String), NoRepo }`, `resolve_repo` / private
    `resolve_within(.., limits)`. The first candidate that `open` serves wins. Otherwise the result
    is the reason of the first candidate. With no candidate, the result is `NoRepo` when the scan was
    exhaustive and otherwise `NotServed("the scan for the repository stopped at its limit and did not find it")`
    (ruling 4).
  - `Verdict { Ok, NoRepo, NotServed(String), NoKey{at,current}, NoToken{at,current}, AmbiguousKey, AmbiguousToken }`
    (ruling 3). `judge` calls the private `judge_with(.., reopen: &dyn Fn(&Path) -> Result<Foreign, NotServed>)`
    with `open`. Any answer other than `Found` is confirmed by `reopen(root)` and a second `lookup`.
    A differing answer or a failed reopen gives `NotServed("index changed while it was read")`
    (ruling 2). A `lookup` SQL error on the first read gives `NotServed("index could not be read")`.
    `at` is `index.commit_sha` and `current` is `head_sha(root) == Some(at)`.
  - The module doc now names `judge` as the code that does the second read, and gives one line on
    `resolve_repo`/`judge`.

One deviation from the plan text, a choice of mine: when `this_root` is a linked worktree, the scan
starts from its main checkout. With `scan_roots_for(this_root)` the scan root would be
`<main>/.worktrees`, so a session in a worktree (like this one) would never find a sibling of its
repository. The test is `a_citing_linked_worktree_finds_a_sibling_of_its_main_checkout`. A mutation
of this line makes that test fail.

`locate` keeps the plan's signature. Task 5 should call `resolve_repo`, which sees exhaustiveness
through `locate_within`.

## TDD evidence

RED. I wrote the tests first. `scripts/with-slot.sh cargo test --lib derived::foreign`:
```
error: could not compile `codescout` (lib test) due to 51 previous errors
  8 error[E0425]: cannot find function `judge` ... 9 `locate` ... 4 `resolve_repo` ... 12 cannot find type `Verdict` ...
```
After the first implementation, 11 tests failed. The cause was in the fixtures: they named the
target folder `target`, and `find_named` never enters `target` (it is in `SKIPPED_DIRS`). I renamed
the fixture folders to `there` and added a doc line on the helper.
```
test result: FAILED. 28 passed; 11 failed
```
GREEN:
```
scripts/with-slot.sh cargo test --lib derived::foreign  -> test result: ok. 39 passed; 0 failed
scripts/with-slot.sh cargo test --lib derived::          -> test result: ok. 516 passed; 0 failed; 6 ignored
scripts/with-slot.sh cargo test --lib identity::         -> test result: ok. 165 passed; 0 failed; 1 ignored
```
Mutation check: I made three mutations together: no own-checkout filter, no second-read
confirmation, and a scan from `this_root` in place of its main checkout. Four tests failed:
`a_citing_linked_worktree_never_finds_itself_or_its_main_checkout`,
`a_copy_of_the_citing_repository_is_found_but_the_citing_checkout_is_not`,
`a_citing_linked_worktree_finds_a_sibling_of_its_main_checkout` and
`a_missing_answer_that_a_second_read_does_not_confirm_is_not_served`. I then reverted the
mutations, and the suite is green again (the `derived::` run above is after the revert).

## Tests added (20)

- Brief: `an_umbrella_member_is_found_by_its_declared_name` (scan limited to `max_depth: 0` so only
  the umbrella path can find it), `a_name_found_in_a_scan_folder_but_in_no_umbrella_is_found`,
  `an_umbrella_member_comes_before_a_scan_folder_checkout_of_the_same_name` (the precondition
  asserts that the scan alone sorts the member last),
  `a_linked_worktree_of_the_target_resolves_to_its_main_checkout` (with and without the scan),
  `a_repository_with_no_declared_name_is_no_repo`, `no_workspace_still_finds_a_sibling_checkout`,
  `a_known_key_is_ok` (key and key+token), `an_unknown_key_at_head_is_a_current_no_key` (NoKey and
  NoToken), `an_unknown_key_in_an_older_index_is_a_not_current_no_key`,
  `a_target_that_has_not_opted_in_or_has_no_index_is_not_served`.
- Ruling 1: `a_copy_of_the_citing_repository_is_found_but_the_citing_checkout_is_not`,
  `a_citing_linked_worktree_never_finds_itself_or_its_main_checkout`.
- Ruling 2: `a_missing_answer_that_a_second_read_does_not_confirm_is_not_served` (the reopen opens
  a different index, or fails), `a_missing_answer_that_a_second_read_confirms_stays` (exactly one
  reread, at the right root), `a_found_answer_needs_no_second_read` (a reopen that panics).
- Ruling 3: `an_ambiguous_token_and_an_ambiguous_key_are_told_apart`.
- Ruling 4: `a_bounded_scan_that_finds_nothing_is_not_served_and_an_exhaustive_one_is_no_repo`
  (`max_dirs: 1`; the reason holds no path).
- Ruling 6: `a_member_that_does_not_exist_or_cannot_be_named_is_skipped` (a missing path, a
  malformed `repo.toml`, a folder outside git; scan limited to roots).
- Extra: `a_citing_linked_worktree_finds_a_sibling_of_its_main_checkout`.

## Final signatures (all in `src/librarian/derived/foreign.rs`)

```rust
pub(crate) fn locate(this_root: &Path, ws: &WorkspaceConfig, name: &RepoName) -> Vec<PathBuf>;
fn locate_within(this_root: &Path, ws: &WorkspaceConfig, name: &RepoName, limits: &ScanLimits) -> (Vec<PathBuf>, bool);
pub(crate) enum Resolved { Served { root: PathBuf, index: Foreign }, NotServed(String), NoRepo }
pub(crate) fn resolve_repo(this_root: &Path, ws: &WorkspaceConfig, name: &RepoName) -> Resolved;
fn resolve_within(this_root: &Path, ws: &WorkspaceConfig, name: &RepoName, limits: &ScanLimits) -> Resolved;
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Verdict { Ok, NoRepo, NotServed(String), NoKey { at: String, current: bool },
    NoToken { at: String, current: bool }, AmbiguousKey, AmbiguousToken }
pub(crate) fn judge(resolved: &Resolved, key: &Key, token: Option<&str>) -> Verdict;
fn judge_with(resolved: &Resolved, key: &Key, token: Option<&str>,
    reopen: &dyn Fn(&Path) -> Result<Foreign, NotServed>) -> Verdict;
// src/tools/onboarding.rs
pub(crate) fn scan_roots_for(repo_root: &Path, workspace: Option<&WorkspaceConfig>) -> Vec<PathBuf>;
```

## Self-review

- Nothing is written in another checkout. The only access is `open` (immutable), `repo_name::read`,
  `head_sha` (a git2 read) and the `find_named` walk.
- `Resolved::Served` holds the one `Foreign` per repository. `judge` borrows it, and only the
  confirmation read opens a second connection, which is dropped at once.
- Reasons are fixed texts with no paths.
- No `#[allow]` is added. The cargo test builds print no warnings.

## Concerns

1. **Ruling 4 as written makes `NoRepo` close to unreachable on a real machine.** `walk_projects`
   (checkouts.rs ~409-480) raises `Bound::Depth` whenever a directory at `max_depth` (3) has any
   non-hidden child directory. The scan root is the folder that holds the repository, so depth 3 is
   `<checkout>/src/<dir>`, which almost always has children. On this machine, a citation with a
   misspelled repository name therefore gives `NotServed("...stopped at its limit...")`, not
   `NoRepo`. If Task 5 makes `NotServed` a note and `NoRepo` a finding, a misspelled name would
   never be a finding. One option: treat `Depth` as exhaustive for this purpose (a checkout whose
   root is deeper than 3 below a scan root is not "near"), and count only `Dirs` and `Deadline` as
   bounded. I followed the ruling literally (`bounded_by == None`), so this is the parent's
   decision. The test fixtures are shallow and so do not show the problem.
2. `find_named` never enters a folder named `target` or `node_modules` (`SKIPPED_DIRS`). A checkout
   whose own folder has one of those names is never found by the scan. It is still found as an
   umbrella member.
3. Size: `foreign.rs` has 1074 lines: 358 of code and 716 of tests. The code is fine at this size.
   If the file must shrink, the natural split is the name-to-verdict part (`locate` through
   `judge_with`, plus their tests) into `derived/foreign/resolve.rs`, or the tests into a sibling
   `foreign_tests.rs` (the repository already uses that pattern, e.g. `link_dir_tests.rs`). I did
   not split it.
4. The confirmation read compares only the `Lookup` answer, not `commit_sha`. If the owner rebuilt
   the index between the two reads and the answer is the same, the result stays, with `at` taken
   from the first read.

## Fix round 1

Commit: `351d51190 fix(derived): a scan stopped only by its depth limit is exhaustive` (not pushed).
Files: `src/librarian/derived/foreign.rs`, `src/librarian/identity/checkouts.rs`, `src/tools/onboarding.rs`.

- **Important (amended ruling 4).** `locate_within` now sets
  `exhaustive = !matches!(report.bounded_by, Some(Bound::Dirs | Bound::Deadline))`. A scan bounded
  only by `Depth` therefore counts as exhaustive. The docs of `locate_within`, `Resolved::NotServed`,
  `Resolved::NoRepo` ("the scan examined every folder to its depth limit") and `resolve_repo` say so.
  New test: `a_scan_stopped_only_by_the_depth_limit_counts_as_exhaustive` uses
  `ScanLimits { max_depth: 1, .. }`. Its precondition calls `find_named` and asserts
  `bounded_by == Some(Bound::Depth)`, because `docs/` lies below the limit. It then expects
  `Resolved::NoRepo`. The `max_dirs: 1` case still expects `NotServed` and passes.
  - Mutation: with `let exhaustive = report.bounded_by.is_none();` restored, the result was
    `a_scan_stopped_only_by_the_depth_limit_counts_as_exhaustive ... FAILED` (panicked at
    foreign.rs:963) and `test result: FAILED. 42 passed; 1 failed`. I reverted it.
- **(2) Layering.** `scan_roots_for` moved, with its doc comment, into
  `src/librarian/identity/checkouts.rs` beside `find_named` as `pub(crate)`. `onboarding.rs`
  (`name_edge`) calls `crate::librarian::identity::checkouts::scan_roots_for`. `foreign.rs` no
  longer imports `crate::tools`. The function had no tests of its own.
- **(3)** `locate` is deleted. The tests call a test helper `located(..)` that runs `locate_within`
  under the default limits. There is no `#[allow]`.
- **(4)** `Verdict::NoKey` and `Verdict::NoToken` are now `{ at, head: Option<String>, current }`,
  where `head = head_sha(root)` and `current = head == Some(at)`. The tests assert `head` (current
  and not current).
- **(6)** `judge_with` now confirms inside `if first != Lookup::Found { .. }`. A single exhaustive
  match then maps every `Lookup`, so no arm is unreachable. `head_sha` is read only for
  `NoKey`/`NoToken`. New tests:
  - `an_ambiguous_answer_that_a_second_read_confirms_stays` checks AmbiguousKey and AmbiguousToken
    with exactly 2 rereads at the target root.
  - `an_ambiguous_answer_that_a_second_read_does_not_confirm_is_not_served` uses a reopen of an index
    where both answers are unique, and expects `NotServed("index changed while it was read")` for
    both.
  - `no_repo_is_judged_no_repo`.
  - Mutation: confirming only `NoKey | NoToken` made both ambiguous tests fail
    (`41 passed; 2 failed`). I reverted it.
  - The ambiguous fixture is shared (`ambiguous()`).

Commands and results after the reverts:
```
scripts/with-slot.sh cargo test --lib derived::foreign   -> test result: ok. 43 passed; 0 failed
scripts/with-slot.sh cargo test --lib derived::          -> test result: ok. 520 passed; 0 failed; 6 ignored
scripts/with-slot.sh cargo test --lib identity::         -> test result: ok. 165 passed; 0 failed; 1 ignored
scripts/with-slot.sh cargo test --lib tools::onboarding  -> test result: ok. 74 passed; 0 failed
```
The test builds print no warnings. The main checkout shows only the two untracked frictions files.

Signatures after the fix: `locate_within(this_root, ws, name, limits) -> (Vec<PathBuf>, bool)`
(private), `resolve_repo`, `judge` and `Resolved` unchanged, and
`Verdict::NoKey { at: String, head: Option<String>, current: bool }` (`NoToken` the same).
`crate::librarian::identity::checkouts::scan_roots_for(repo_root: &Path, workspace: Option<&WorkspaceConfig>) -> Vec<PathBuf>`.

Remaining concerns: the first report's concern 1 is resolved. Concerns 2-4 still stand: the
scan skips `target` and `node_modules`; the file has 1172 lines, mostly tests; the confirmation
compares the `Lookup` answer only.
