# Task 5 report: the scanners read the text files

Commit: ac904052a fix(prompts): the dead-call scan reads the box text files and the doc-ref audit leaves them out like the other prompt payloads

## Implemented
- `src/librarian/tools/audit_doc_refs/mod.rs`: `"docs/boxes/context-engineering/composition/files/**"` added to `DEFAULT_AUDIT_EXCLUDES` (after the `runs/**` entry) plus a 2-line doc paragraph. Test `prompt_payload_excludes_survive_a_glob_widening_but_spare_the_readme`: temp tree gets `docs/boxes/context-engineering/composition/files/k/a.md`, widened include set gains `docs/**/*.md`, the unguarded sanity count goes 5 -> 6, comments/messages no longer say "four"/"five".
- `tests/doc_tool_refs.rs` (`present_tense_surfaces`): `walk_md(&root.join("docs/boxes/context-engineering/composition/files"), &mut out);` between guides and architecture. A missing folder is harmless: `walk_md` returns on a failing `read_dir` (`let Ok(entries) ... else { return; }`); the tests passed with the folder absent.
- Fixture note: no adaptation needed beyond the brief (the existing fixture already uses a widened glob vector).

## TDD
- RED: `scripts/with-slot.sh cargo test --lib audit_doc_refs::tests::prompt_payload_excludes` failed: left `["src/prompts/README.md", "docs/boxes/context-engineering/composition/files/k/a.md"]`, right `["src/prompts/README.md"]` (the file was not excluded; expected).
- GREEN: same command passes; `cargo test --lib audit_doc_refs` 200 passed; `cargo test --test doc_tool_refs` 31 passed; `cargo clippy --lib --tests -- -D warnings` clean; `rustfmt --edition 2021 --check` clean on both files.

## Mutation checks
- Remove the exclude: the RED run above is exactly that state; the test fails.
- Remove the `walk_md` line: no committed test can see it (the folder does not exist yet). Manual probe: planted `files/zz/a.md` containing `artifact_augment(foo=1)`; with the line, `a_documented_call_names_a_live_tool` FAILED naming `.../files/zz/a.md:1`; without the line it passed. Planted folder removed, line restored (worktree clean afterwards apart from the two modified files, then committed).

## Concerns
- The `walk_md` addition has no permanent test until Task 6+ creates the folder with real files (`the_scan_is_not_reading_an_empty_corpus` only requires >50 surfaces). Covered by the manual probe only.
- Incident during mutation: `git checkout -- tests/doc_tool_refs.rs` reverted my edit as well; re-applied before the final test run and commit.
