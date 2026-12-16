> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 3 section after the line of dashes.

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

### Task 3: Find a checkout by its declared name

**Files:**
- Modify: `src/librarian/identity/checkouts.rs`

**Interfaces:**
- Produces: `pub fn find_named(name: &RepoName, roots: &[PathBuf], limits: &ScanLimits) -> NamedReport` with `pub struct NamedReport { pub found: Vec<PathBuf>, pub bounded_by: Option<Bound> }`; `found` holds git roots, sorted, without duplicates.
- The walk of `scan_with` becomes a private `walk_projects(roots, limits, expired, on_project: &mut dyn FnMut(&Path, &Path))` that calls `on_project(dir, top)` for each directory the walk visits; `scan_with` calls it with `Scan::visit_project`. The behaviour of `scan` does not change.

- [ ] **Step 1: Write the failing tests** in the existing `tests` module, with its fixtures for temp trees:
  - `find_named_returns_the_checkouts_that_declare_the_name`: two checkouts under one root, `repo.toml` names `a` and `b`; `find_named("a")` returns only the first.
  - `find_named_judges_no_history`: a checkout of another history than the caller's is returned (no root-commit walk happens; pass no `this_git_root`).
  - `find_named_respects_depth_and_deadline_bounds`: a checkout at depth 4 is not found and `bounded_by == Some(Bound::Depth)`.
  - `find_named_does_not_follow_links_or_enter_hidden_folders`: as `scan` (reuse its fixture shapes).

- [ ] **Step 2: Run to verify they fail.** Run: `scripts/with-slot.sh cargo test --lib identity::checkouts::tests::find_named`. Expected: FAIL.

- [ ] **Step 3: Extract `walk_projects`** from `scan_with` and add `find_named`, which reads `repo_name::read(git_root)` of each project (`git_root_within`, as `visit_project`) and keeps the roots whose name is `name`. Run the whole `identity::checkouts` module: every existing test must still pass unchanged.

- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib identity::checkouts`. Expected: PASS, old and new.

- [ ] **Step 5: Commit** `checkouts.rs`: `feat(identity): find_named finds a checkout by its declared name`.

---

