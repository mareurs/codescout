> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 5 section after the line of dashes.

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

