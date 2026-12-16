> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 2 section after the line of dashes.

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

