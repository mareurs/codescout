> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 4 section after the line of dashes.

# Checked citations of another repository: implementation plan

**Goal:** `codescout box check <collection>` reports a `[[repo/key]]` or `[[repo/key:TOKEN]]` citation in a live entry that names a repository, a document or a token that does not exist, and writes nothing in any other repository.

**Architecture:** A new module `derived/foreign.rs` opens the derived index of another checkout `immutable=1` (no file created or changed), looks a key and a token up in it, and turns a repository name into a verdict. `checkouts::find_named` finds a checkout by its declared name. `box check` takes the citations from the entry text with `grammar::extract` and adds a `cross_repo` finding list and notes.

**Tech Stack:** Rust, `rusqlite` (URI open flags), `git2` (read of `HEAD`), the existing `librarian::identity` and `librarian::derived` modules.

**Spec:** `docs/superpowers/specs/2026-12-15-cross-repo-citations-design.md` (read it first; this plan follows its § Design). Bug: `docs/boxes/quality/bugs/2026-12-14-a-box-entry-cannot-refer-to-a-file-or-an-entry-of-another.md`.

## Global Constraints

- Work in the linked worktree `.worktrees/cross-repo-citations` (branch `feat/cross-repo-citations`, from `experiments`). Targeted tests: `scripts/with-slot.sh cargo test ...`. The gate `./scripts/gate.sh` runs once at integration.
- No write of any kind in a repository other than the one checked: no file, no `-shm` or `-wal`, no lock, no refresh, no build of its index.
- A note never changes the exit code of `box check`; a finding does (`Findings::is_empty`).
- A repository is named by `.codescout/repo.toml` (`repo_name::read`). A repository without it is named `repo` by the index and is not citable.
- Agent-facing text states the current behaviour only, with no history. Every text of the repository is English.
- Commit by path: never `git add` a directory; `git add -- <file>` for each file, then `git commit -m ... -- <those files>`. End each message with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. No push.
- One `foreign::open` per repository per `box check` run, not per citation. A collection with no foreign citation opens nothing.

## Review Focus

Each line below has its test in the task that owns the code.

1. A target index whose newest rows are still in the WAL: the view is the older commit, so a missing key is a note, not a finding (Task 1, Task 4).
2. A target folder that the user cannot write to (`.codescout` mode 555): the index is still served (Task 1).
3. A citation that names the citing repository's own name is not foreign (Task 5).
4. An archived or terminal entry with a broken citation is not reported (Task 5).
5. A `workspace.toml` that is absent or unreadable: the check still runs, by scan folders, with a note (Task 4, Task 5).

---

### Task 4: From a repository name to a verdict

**Files:**
- Modify: `src/librarian/derived/foreign.rs`, `src/tools/onboarding.rs` (make `scan_roots_for` `pub(crate)`)

**Interfaces:**
- Consumes: `open`, `lookup`, `head_sha` (Tasks 1-2), `checkouts::find_named` (Task 3), `current_project::{resolve, linked_checkout}`, `workspace::{WorkspaceConfig, Umbrella}`.
- Produces:
  - `pub(crate) fn locate(this_root: &Path, ws: &WorkspaceConfig, name: &RepoName) -> Vec<PathBuf>`: the main-checkout roots whose declared name is `name`: first the members of this checkout's umbrella, then `find_named` over `scan_roots_for(this_root, Some(ws))`, deduplicated, in that order. A linked worktree is replaced by its main checkout. This repository's own root is never returned.
  - `pub(crate) enum Resolved { Served { root: PathBuf, index: Foreign }, NotServed(String), NoRepo }`
  - `pub(crate) fn resolve_repo(this_root: &Path, ws: &WorkspaceConfig, name: &RepoName) -> Resolved`: the first candidate of `locate` that `open` serves; else `NotServed` with the reason of the first candidate; else `NoRepo`.
  - `pub(crate) enum Verdict { Ok, NoRepo, NotServed(String), NoKey { at: String, current: bool }, NoToken { at: String, current: bool }, AmbiguousKey }`
  - `pub(crate) fn judge(resolved: &Resolved, key: &Key, token: Option<&str>) -> Verdict`: `current` is `index.commit_sha == head_sha(root)`.

- [ ] **Step 1: Write the failing tests** with two or three `opted_in` checkouts and a hand-built `WorkspaceConfig` (an `Umbrella { name, members }`; the citing checkout inside it).
  - `an_umbrella_member_is_found_by_its_declared_name`.
  - `a_name_found_in_a_scan_folder_but_in_no_umbrella_is_found`: the target is a sibling folder of the citing checkout.
  - `an_umbrella_member_comes_before_a_scan_folder_checkout_of_the_same_name`.
  - `a_linked_worktree_of_the_target_resolves_to_its_main_checkout`: use `testkit::linked_worktree`.
  - `a_repository_with_no_declared_name_is_no_repo`: the target has no `repo.toml`.
  - `no_workspace_still_finds_a_sibling_checkout`: `WorkspaceConfig::default()`. (Review Focus 5.)
  - `a_known_key_is_ok`, `an_unknown_key_at_head_is_a_current_no_key`.
  - `an_unknown_key_in_an_older_index_is_a_not_current_no_key`: commit once more in the target after its index was built; `current == false`, `at` is the older sha. (Review Focus 1.)
  - `a_target_that_has_not_opted_in_or_has_no_index_is_not_served`.

- [ ] **Step 2: Run to verify they fail.** Run: `scripts/with-slot.sh cargo test --lib derived::foreign`. Expected: FAIL.

- [ ] **Step 3: Implement `locate`, `resolve_repo`, `judge`.** The umbrella name comes from `current_project::resolve(this_root, ws)` (`.umbrella`); its members are the `Umbrella.members` paths, each mapped to its git root (and to the main checkout by `linked_checkout`) before `repo_name::read`. A name that cannot be read is skipped, not an error.

- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib derived::foreign`. Expected: PASS.

- [ ] **Step 5: Commit** `foreign.rs`, `onboarding.rs`: `feat(derived): foreign::resolve_repo and judge turn a repo name into a verdict`.

---

