# Checked citations of another repository: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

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

### Task 1: Read a foreign index without writing

**Files:**
- Create: `src/librarian/derived/foreign.rs`
- Modify: `src/librarian/derived/mod.rs` (declare `pub(crate) mod foreign;`)

**Interfaces:**
- Produces:
  - `pub(crate) struct Foreign { pub conn: rusqlite::Connection, pub repo_name: String, pub commit_sha: String }`
  - `pub(crate) struct NotServed(pub String)`: a reason that names no path (`Display` prints it).
  - `pub(crate) fn open(git_root: &Path) -> Result<Foreign, NotServed>`

- [ ] **Step 1: Write the failing tests** in `foreign.rs` `#[cfg(test)] mod tests`. Build a target with `testkit::opted_in(&[(".codescout/repo.toml", "name = \"target\"\n"), ("docs/a.md", "# A\n")])`, build its index with `reader::open_fresh(&root)` and drop the result.
  - `open_names_the_repository_and_the_commit`: `open(&root)` gives `repo_name == "target"` and a 40-character `commit_sha` equal to `HEAD`.
  - `open_changes_nothing_in_the_target`: the list of `(name, len, mtime)` of `<root>/.codescout/` is equal before and after `open`, and after dropping the `Foreign`; no name ends in `-wal` or `-shm`.
  - `a_target_folder_the_user_cannot_write_is_served` (unix): `chmod 555` on `<root>/.codescout`; skip the test when a probe file can still be created there (a user that the mode does not bind); `open` is `Ok`.
  - `an_absent_index_is_not_served`: no `derived.db`; `NotServed` text contains `no derived index` and does not contain the root path.
  - `a_file_that_is_not_an_index_is_not_served`: `derived.db` holds 64 bytes of text; `NotServed`.
  - `a_newer_schema_is_not_served`: set `PRAGMA user_version = <SCHEMA_VERSION + 1>` through an ordinary connection first; `NotServed` text contains `schema`.
  - `rows_still_in_the_wal_are_not_seen`: hold a writer connection with `PRAGMA wal_autocheckpoint = 0`, run `UPDATE checkout SET commit_sha = 'ffff...'` (40 `f`), commit, keep the writer open; `open` gives the old `commit_sha`. (Review Focus 1.)

- [ ] **Step 2: Run to verify they fail**

Run: `scripts/with-slot.sh cargo test --lib derived::foreign -- --nocapture`
Expected: compile error, `foreign` module not found.

- [ ] **Step 3: Implement `open`** in `foreign.rs`. Open `<git_root>/.codescout/derived.db` through `rusqlite::Connection::open_with_flags` with the URI `file:<path>?immutable=1` and `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_URI | SQLITE_OPEN_NO_MUTEX` (percent-encode the path). Never call `schema::open`. Check that the path is a regular file (`symlink_metadata`, as `vectors.rs` reads its sidecar), then `PRAGMA user_version` against `schema::SCHEMA_VERSION` (make the constant `pub(crate)` if it is not), then read `repo_name` and `commit_sha` from the one `checkout` row. Any sqlite error becomes `NotServed` with a fixed text per cause (`no derived index`, `not a derived index`, `index of another schema`, `index could not be read`).

- [ ] **Step 4: Run to verify they pass**

Run: `scripts/with-slot.sh cargo test --lib derived::foreign`
Expected: PASS.

- [ ] **Step 5: Commit** `src/librarian/derived/foreign.rs` and `src/librarian/derived/mod.rs`: `feat(derived): foreign::open reads another checkout's index immutable`.

---

### Task 2: Look a key and a token up

**Files:**
- Modify: `src/librarian/derived/foreign.rs`

**Interfaces:**
- Consumes: `Foreign` (Task 1).
- Produces:
  - `pub(crate) enum Lookup { Found, NoKey, AmbiguousKey, NoToken }`
  - `pub(crate) fn lookup(conn: &rusqlite::Connection, key: &Key, token: Option<&str>) -> rusqlite::Result<Lookup>`
  - `pub(crate) fn head_sha(git_root: &Path) -> Option<String>`: the `HEAD` commit by `git2`, `None` on any error.

- [ ] **Step 1: Write the failing tests.** Use `testkit::build_files` (its `Built.conn` is an in-memory index). First run a probe in the test to print `SELECT rel_path, "key" FROM document` and use the keys the fixture really gets.
  - `a_document_key_is_found`, `an_unknown_key_is_no_key`.
  - `a_token_of_the_document_is_found`: a document with a heading entry `F-3`; `lookup(conn, key, Some("F-3"))` is `Found`.
  - `an_unknown_token_is_no_token`: the document exists, the token does not.
  - `a_key_that_two_documents_hold_is_ambiguous`: two files that the key rules give one key; the `problem` table holds a `key_collision`; `lookup` is `AmbiguousKey` (with and without a token).
  - `head_sha_reads_the_commit_of_a_checkout`: equals `git rev-parse HEAD`; `None` for a folder that is not a repository.

- [ ] **Step 2: Run to verify they fail.** Run: `scripts/with-slot.sh cargo test --lib derived::foreign::tests::a_`. Expected: FAIL, `lookup` not defined.

- [ ] **Step 3: Implement `lookup` and `head_sha`.** `lookup` selects the `rel_path`s of `document` rows where `"key" = ?`, and also reads `problem` for kind `key_collision` and that key; none gives `NoKey`; a collision or two rows gives `AmbiguousKey`; with a token, `entry(rel_path, token)` decides `Found` or `NoToken`.

- [ ] **Step 4: Run the module tests.** Expected: PASS.

- [ ] **Step 5: Commit** `foreign.rs`: `feat(derived): foreign::lookup finds a key and a token in a foreign index`.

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

### Task 5: `box check` reports the citations

**Files:**
- Modify: `src/cli/boxes/check.rs`

**Interfaces:**
- Consumes: `grammar::extract`, `Reference`, `foreign::{resolve_repo, judge, Verdict, Resolved}`, `repo_name::read`, `workspace::{load, default_config_path}`.
- Produces: `Findings.cross_repo: Vec<String>` (a finding list, in `is_empty`, in `render_text`, and in both JSON objects of `check_with` as `"cross_repo"`, as `layout`); notes go to `Findings.notes`. Helper `fn cross_repo_findings(root: &Path, loaded: &LoadedCollection) -> (Vec<String>, Vec<String>)` returning `(findings, notes)`.
- Line formats (the same text in `render_text` and JSON):
  - finding: `<entry rel_path>:<line>: [[<repo>/<key>]] names no checkout called <repo> (looked in the umbrella, then beside this repository)`; `... holds no document with the key <key> (<repo> at <sha7>)`; `... holds no entry <TOKEN> in <key> (<repo> at <sha7>)`; `... names a key that two documents of <repo> hold`.
  - note, one per repository: `<N> citation(s) of <repo> not checked: <reason>` for `NotServed`, and `<N> citation(s) of <repo> not checked: its index is at <sha7>, HEAD is <sha7>` for a not-current `NoKey` or `NoToken`.

- [ ] **Step 1: Write the failing tests** in the existing test module of `check.rs` (a temp citing checkout with a box and a target checkout built as in Task 4; the workspace is the `LIBRARIAN_WORKSPACE` file of the test, set through the existing test-env guard of this file or `test-env-isolation`):
  - `a_citation_of_a_missing_key_of_another_repository_is_a_finding`, `a_citation_of_a_missing_token_is_a_finding`, `a_citation_of_a_present_key_and_token_is_clean`.
  - `a_citation_in_a_code_fence_or_as_a_label_is_not_read`.
  - `a_citation_of_an_unknown_repository_is_a_finding`.
  - `a_target_that_is_not_served_is_one_note_for_all_its_citations_and_no_finding`: three citations of one repository, one note, `is_empty()` true.
  - `a_missing_key_in_an_older_index_is_a_note`.
  - `a_citation_that_names_this_repository_is_not_foreign`. (Review Focus 3.)
  - `an_archived_entry_and_a_terminal_entry_are_not_read`. (Review Focus 4.)
  - `a_collection_with_no_foreign_citation_opens_no_other_repository`: point the workspace at a folder that cannot be read; no note appears.
  - `an_unreadable_workspace_file_is_a_note_and_the_check_runs`. (Review Focus 5.)
  - `the_finding_changes_the_exit_code_and_the_note_does_not`: through `check_with`.

- [ ] **Step 2: Run to verify they fail.** Run: `scripts/with-slot.sh cargo test --lib cli::boxes::check::`. Expected: FAIL.

- [ ] **Step 3: Implement.** In `findings()`, call `cross_repo_findings` after `ref_findings`; read the text of each live entry as `outside_evidence` does; skip `archived` and `StatusClass::Terminal` entries as `ref_findings` does; group the foreign citations by repository name; call `resolve_repo` once per repository and `judge` once per citation. The workspace: `LIBRARIAN_WORKSPACE`, else `workspace::default_config_path()`, through `workspace::load`; an error gives `WorkspaceConfig::default()` and one note (`workspace.toml not read: <reason>; checked without an umbrella`). Never call `librarian::load_workspace_config`.

- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib cli::boxes::check::`. Expected: PASS, with every older test of the module unchanged.

- [ ] **Step 5: Commit** `check.rs`: `feat(box): check reports the citations of another repository`.

---

### Task 6: End to end, prompt text, the bug

**Files:**
- Modify: `tests/cli_box.rs` (new test), the prompt surfaces that describe `box check` (find them with `grep -rn "box check" src/prompts .codescout/system-prompt.md`), `docs/boxes/quality/bugs/2026-12-14-a-box-entry-cannot-refer-to-a-file-or-an-entry-of-another.md`.

**Interfaces:**
- Consumes: the `codescout box <collection> check` binary path, as the other tests of `tests/cli_box.rs` run it.

- [ ] **Step 1: Write the failing test** `a_citation_of_another_repository_is_checked_through_the_binary`: two temp checkouts (`citer`, `target`; `target` has `repo.toml`, an entry and a built index; `citer` has a box with one entry citing `[[target/<key>]]` and `[[target/<missing>]]`), a `workspace.toml` that holds both in one umbrella, set through `LIBRARIAN_WORKSPACE`. Assert: exit code 1; stdout names the missing key once and not the present one; after the run, the listing of `target/.codescout/` is unchanged. Then delete `target/.codescout/derived.db` and assert exit code 0 and a `not checked` note.

- [ ] **Step 2: Run to verify it fails.** Run: `scripts/with-slot.sh cargo test --test cli_box a_citation_of_another_repository`. Expected: FAIL before Task 5 is merged into the worktree, PASS after.

- [ ] **Step 3: Prompt text.** Where a prompt surface lists what `box check` reports, add one line: a `[[repo/key]]` citation of another repository is checked against that repository's derived index, read-only; a repository that is not served is a note. State the current behaviour only.

- [ ] **Step 4: The bug.** In the bug of 2026-12-14, correct the Evidence: the index does write a `cross_repo` edge; the grammar parses the form; the gap was that `box check` read no citation and no repository was found by name. Record the decisions of the spec in § Suggested fix. Do not close it: closing waits for the merge (`codescout box quality/bugs` verbs, provenance as for the nested-collections bug).

- [ ] **Step 5: Gate and commit.** Run `./scripts/gate.sh` once in the worktree (long: `run_in_background=true`, wait for the wake). Commit the files by path: `feat(box): checked citations of another repository, end to end`.

---

## Self-review

- **Spec coverage:** reading without a write (Task 1), key and token and the three target kinds (Task 2), find by name, umbrella first, worktree to main (Tasks 3-4), freshness rule and notes (Tasks 4-5), citations from the text (Task 5), read-only proof end to end (Task 6), bug text and prompt surface (Task 6). Deferred by the spec and not planned: anchors on a file of another repository, a `--repo` form.
- **Types:** `Foreign`, `NotServed`, `Lookup`, `Resolved`, `Verdict` are defined once (Tasks 1, 2, 4) and used under the same names in Task 5.
- **Proportion:** the plan holds signatures, test names and exact line formats; bodies are left to the builder.
