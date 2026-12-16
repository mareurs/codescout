> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 1 section after the line of dashes.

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

