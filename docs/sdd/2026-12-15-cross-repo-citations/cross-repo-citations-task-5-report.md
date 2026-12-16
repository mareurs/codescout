# Task 5 report: `box check` reports the citations of another repository

Status: DONE_WITH_CONCERNS. Commit: `188a5a641 feat(box): check reports the citations of another repository` (branch `feat/cross-repo-citations`, not pushed).

## What I did

`src/cli/boxes/check.rs`:
- New field `Findings.cross_repo: Vec<String>`, with a doc comment in the style of the fields beside it. It is in `is_empty`, in `render_text` (label `cross-repo citations`, after `layout`) and in both JSON objects of `check_with` (`"cross_repo"`).
- `findings(root, key)` has the same signature. It calls `findings_with(root, key, workspace_from_env)`. `findings_with` takes a workspace provider `impl FnOnce() -> (WorkspaceConfig, Option<String>)`, so a test injects the workspace and never touches the environment.
- The new code is in one group after `ref_findings` (a `// --- Citations of another repository` block):
  - `ForeignCitation`: rel_path, line, repo, key, token.
  - `cross_repo_findings(root, loaded, workspace)`: returns (findings, notes). It calls the provider only when at least one foreign citation exists, and the workspace note comes first among the notes.
  - `workspace_from_env()`: the only reader of the environment. It reads `LIBRARIAN_WORKSPACE` when it is set and not empty, and calls `load_workspace_for_check`.
  - `load_workspace_for_check(env_path: Option<PathBuf>)`: it uses the given path, else `workspace::default_config_path()`, and reads the file with `workspace::load`. It never calls `librarian::load_workspace_config`. On an error it gives `WorkspaceConfig::default()` and the note `workspace.toml not read: <one_line reason>; checked without an umbrella`.
  - `foreign_citations(root, loaded)`: reads only the live entries: not archived, and status class not terminal (the same filter as `ref_findings`). It reads the text as `outside_evidence` does and takes the citations with `grammar::extract`. It keeps only `File`/`Entry` citations with `repo: Some(r)` where `r` is not the name in `repo_name::read(root)`. When the read gives None or an error, it excludes no citation.
  - `judge_citations(citations, resolve: &mut dyn FnMut(&RepoName) -> Resolved)`: it caches `Resolved` by name (one `resolve_repo` per repository) and calls `judge` once per citation. It writes the line formats of DECISION 5 word for word. NotServed and non-current NoKey/NoToken become one note per (repository, reason), with `citation`/`citations`, in order of first appearance. `HEAD is unreadable` is used when `head` is None.
  - `short_sha`: the first 7 characters.
- New test module `cross_repo_tests` (15 tests).

`src/librarian/derived/foreign.rs` (dead code, DECISION 7): I removed the field `Foreign.repo_name`. No production code read it. `open` now selects `commit_sha` only, and still requires a `checkout` row. The four tests that asserted `repo_name == "target"` now assert `commit_sha == head_sha(..)`. `open_names_the_repository_and_the_commit` is renamed `open_names_the_commit`. Nothing else was removed: every other item is now reached from production.

## Fixtures

The target is made with `testkit::opted_in` (files include `.codescout/repo.toml` = `target`) and `reader::open_fresh`, at `<tmp>/checkout`. The citing checkout `home` (named `home`, with the box `l`) is made with `testkit::committed_checkout` at `<tmp>/home`, in the same temp folder. The scan from `home` (its parent folder) finds the target with `WorkspaceConfig::default()`, so no test needs an umbrella or the real `workspace.toml`. Entries are written uncommitted. Their body starts at line 8.

The exit-code test must reach `findings()` through `check_box`/`check_with`, and `findings()` reads the real environment. That test therefore runs in a child process (`platform::test_child::run`, the sanctioned pattern in `docs/conventions/test-env-isolation.md`), with `LIBRARIAN_WORKSPACE` set to a missing file in the parent's temp dir. It never reads `~/.config/librarian/workspace.toml`, and it also exercises the env edge and the "workspace not read" note end to end.

## TDD evidence

RED (stubs returning empty results, field and wiring in place):
```
scripts/with-slot.sh cargo test --lib cli::boxes::check
... cross_repo_tests::a_citation_of_a_missing_key_of_another_repository_is_a_finding ... FAILED
... a_citation_of_a_missing_token_is_a_finding ... FAILED
... a_citation_of_an_unknown_repository_is_a_finding_that_names_the_scan_depth ... FAILED
... a_target_that_is_not_served_is_one_note_for_all_its_citations_and_no_finding ... FAILED
... a_missing_key_in_an_older_index_is_a_note ... FAILED
... an_ambiguous_key_and_an_ambiguous_token_are_findings ... FAILED
... each_repository_is_resolved_once ... FAILED
... an_unreadable_workspace_file_is_a_note_and_the_check_runs ... FAILED
... the_finding_changes_the_exit_code_and_the_note_does_not ... FAILED
... an_archived_entry_and_a_terminal_entry_are_not_read ... FAILED (fixture precondition; fixed: archived = an `archived:` frontmatter key, not an archive/ folder)
test result: FAILED. 88 passed; 10 failed
```
Against the stubs, five negative tests passed (they assert that nothing is reported). I proved them with the mutations below.

GREEN:
```
scripts/with-slot.sh cargo test --lib cli::boxes::check   -> test result: ok. 98 passed; 0 failed
scripts/with-slot.sh cargo test --lib derived::           -> test result: ok. 520 passed; 0 failed; 6 ignored
scripts/with-slot.sh cargo test --lib identity::          -> test result: ok. 165 passed; 0 failed; 1 ignored
scripts/with-slot.sh cargo test --test cli_box            -> test result: ok. 374 passed; 0 failed
scripts/with-slot.sh cargo clippy --lib --tests --no-default-features -- -D warnings -> clean
rustfmt --edition 2021 --check (both files)               -> clean
```

## Mutations (each applied alone, then the file restored; all 13 killed)

| Mutation | Killed by |
|---|---|
| drop the own-name filter | a_citation_that_names_this_repository_is_not_foreign |
| read archived entries | an_archived_entry_and_a_terminal_entry_are_not_read |
| read terminal entries | an_archived_entry_and_a_terminal_entry_are_not_read |
| read the workspace before the citations are known (`if citations.is_empty()` -> `if false`) | no_foreign_citation, names_this_repository, code_fence_or_label, archived_and_terminal (the provider panics) |
| `is_empty` ignores `cross_repo` | exit-code test, missing-key test, unknown-repository test |
| JSON without extra drops `cross_repo` | exit-code test |
| JSON with extra drops `cross_repo` | exit-code test |
| text drops the `cross-repo citations` list | exit-code test |
| NoKey ignores `current` | a_missing_key_in_an_older_index_is_a_note |
| code read as text (backticks stripped before `extract`) | a_citation_in_a_code_fence_or_as_a_label_is_not_read |
| resolve once per citation | each_repository_is_resolved_once |
| one note per citation instead of per (repo, reason) | not-served test, older-index test |
| token dropped before `judge` | missing-token, ambiguous, older-index tests |

## Dead-code check

```
scripts/with-slot.sh cargo check --lib --no-default-features 2>&1 | grep -E -A3 "^warning|^error|Finished"
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 22.66s
scripts/with-slot.sh cargo check --lib 2>&1 | grep -E -A3 "^warning|^error|Finished"
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 32.89s
```
There are no warnings at all. Before the removal, the only warning left was `field repo_name is never read` (foreign.rs:32). Nothing remains in `checkouts.rs` either.

## Self-review

- The line formats match DECISION 5 word for word. They are pinned by exact-string asserts: missing key, missing token, NoRepo (both forms, depth 3), AmbiguousKey, AmbiguousToken, the not-served note (1 and 3 citations), and the older-index note.
- `findings(root, key)` has the same signature, and nothing calls `load_workspace_config`.
- A collection with no foreign citation never calls the provider, so it reads no workspace file and resolves nothing. Tests prove this with a panicking provider.
- `repo_name::read(root)` is read once per check, even when no citation names a repository. It reads only this repository's own file.
- The entry text is read a second time, beside `outside_evidence`, in the same way. Unread files are already findings and are skipped here.

## Concerns

1. Size: `check.rs` is now about 3,390 lines, of which about 400 are the new test module. If it is split, `cross_repo_findings` .. `short_sha` plus `cross_repo_tests` would become a submodule `src/cli/boxes/check/cross_repo.rs` (needs `findings_with`, `Findings`, `load_collection_lenient`). I did not split it.
2. Text label: `cross-repo citations` (other labels are spaced words such as `tag drift`). The JSON key is `cross_repo`. Change it if the controller wants the bare `cross_repo` label.
3. Prompt surfaces and docs: the spec says the prompt surfaces that describe `box check` change in the same commit as the behaviour (`src/prompts/README.md`). This task was scoped to `check.rs` (+ foreign.rs), so I changed no prompt text, no module doc of `check.rs` and no scope line (`Scope: this collection folder ...`). The bug 2026-12-14 update named in the spec is also left for a later task.
4. Deviation in form: the workspace injection is a provider closure (`impl FnOnce() -> (WorkspaceConfig, Option<String>)`), not a bare `&WorkspaceConfig`. This lets a test prove that the workspace is not read. Inside, `judge_citations` takes a resolver, so a test can count resolutions.
