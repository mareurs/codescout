# Task 1 report: Read a foreign index without writing

Status: DONE (one note under Concerns)

Commit: `e2ac48dd8 feat(derived): foreign::open reads another checkout's index immutable`
Files: `src/librarian/derived/foreign.rs` (new), `src/librarian/derived/mod.rs` (`pub(crate) mod foreign;`).
`schema.rs` unchanged: `SCHEMA_VERSION` and `derived_catalog_in` are already `pub`.

## What was done

- `Foreign { conn, repo_name, commit_sha }`, `NotServed(pub String)` (Display prints the text), `open(git_root)`.
- `open`: `symlink_metadata` on `<root>/.codescout/derived.db` (absent -> `no derived index`; not a regular file -> `not a derived index`), then `Connection::open_with_flags` on `file:///...?immutable=1` with `READ_ONLY | URI | NO_MUTEX`. The URI comes from `url::Url::from_file_path` (the `url` crate is already a dependency), which percent-encodes `%`, `?`, `#` and spaces; the query is set after with `set_query`. `schema::open` is never called.
- `PRAGMA user_version`: 0 -> `not a derived index`; not `SCHEMA_VERSION` -> `index of another schema`; SQLITE_NOTADB -> `not a derived index`; any other sqlite error -> `index could not be read`. Then `SELECT repo_name, commit_sha FROM checkout` (a failure -> `index could not be read`).
- No reason names a path.

## TDD evidence

RED: with `open` stubbed to return `Err("RED STUB")` (first run failed to compile on a test helper borrow, fixed):

    test result: FAILED. 0 passed; 8 failed; 0 ignored; 0 measured; 13205 filtered out

GREEN (stub removed):

    scripts/with-slot.sh cargo test --lib derived::foreign
    running 8 tests ... open_names_the_repository_and_the_commit ok, open_changes_nothing_in_the_target ok,
    a_target_folder_the_user_cannot_write_is_served ok, an_absent_index_is_not_served ok,
    a_file_that_is_not_an_index_is_not_served ok, a_newer_schema_is_not_served ok,
    rows_still_in_the_wal_are_not_seen ok, a_path_with_uri_metacharacters_is_served ok
    test result: ok. 8 passed; 0 failed

    scripts/with-slot.sh cargo test --lib derived::
    test result: ok. 485 passed; 0 failed; 6 ignored

Tests are the 7 of the brief plus `a_path_with_uri_metacharacters_is_served` (index copied under `a b%41?c#d`).

## Read-only folder test

The user is not root: the mode-555 probe write failed, so the test ran for real (it is not skipped) and `open` was `Ok`. A `Restore` drop guard returns the mode to 755 so the temp dir is removed. The test skips itself with a message when the user is bound by nothing (root).

## Self-review

- The WAL test holds a second writer connection with `wal_autocheckpoint = 0` and an uncommitted-to-main-file update; `open` sees the old `HEAD` sha. This is Review Focus 1 and 2 covered.
- `open_changes_nothing_in_the_target` compares `(name, len, mtime)` of `.codescout/` before open, while open, and after drop, and asserts no `-wal`/`-shm` name.
- `rustfmt --check` passes (pre-commit hook ran it on committed bytes).

## Concerns

- A transient `dead_code` warning: `field conn is never read` (and likely `open`/`NotServed` outside tests until Task 2 and Task 4 use them). `cargo clippy -D warnings` at the gate will pass only once those tasks land. No `#[allow]` was added.
- A `checkout` table with zero rows maps to `index could not be read`; a table with more than one row would take the first (the schema holds one).
- Main checkout: `git -C /home/marius/work/claude/codescout status --short` shows only the two untracked frictions files.
