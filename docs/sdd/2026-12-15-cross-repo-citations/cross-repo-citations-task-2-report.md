# Task 2 report: look a key and a token up

Status: DONE_WITH_CONCERNS (one deviation from the brief, see Concerns).

Commit: 2681b0a35 feat(derived): foreign::lookup finds a key and a token in a foreign index
File changed: src/librarian/derived/foreign.rs (only this file).

## What was done
- Added `Lookup { Found, NoKey, AmbiguousKey, NoToken }`, `lookup(conn, key, token)` and `head_sha(git_root)` (git2 `Repository::open` + `head().peel_to_commit()`, `None` on any error; no write).
- `lookup`: reads `document` rows with `"key" = ?` (LIMIT 2) and a `duplicate_key` row of `problem`; collision or 2+ holders is `AmbiguousKey`; none is `NoKey`; with a token, `entry(rel_path, token)` decides `Found` / `NoToken`.
- Task 1 review fixes: (1) `open_immutable` makes the path absolute with `std::path::absolute` (test `a_relative_git_root_is_served`); (2) WAL test asserts the UPDATE changed 1 row, `listing` now also records the metadata of `.codescout` itself; (3) module doc gains the torn-read sentence.

## Probe (real fixture keys)
`build_files` with `docs/alpha.md`, `docs/x/alpha.md`, `docs/trackers/beta.md`, `docs/boxes/quality/bugs/2026-01-01-one.md` gave keys `alpha`, `alpha`, `beta`, `2026-01-01-one` (the file stem). The collision is recorded as problem kind `duplicate_key` (key `alpha`, rel_paths both holders), and BOTH document rows keep the key. A `## F-3 — first` heading is an entry with token `F-3` (a `## F-3 first` without the dash is not).

## TDD evidence
RED: `scripts/with-slot.sh cargo test --lib derived::foreign::tests::a_` -> `error[E0425]: cannot find function \`lookup\` in this scope` (x10).
GREEN: `cargo test --lib derived::foreign` -> `test result: ok. 16 passed; 0 failed` (tests: a_document_key_is_found, an_unknown_key_is_no_key, a_token_of_the_document_is_found, an_unknown_token_is_no_token, a_key_that_two_documents_hold_is_ambiguous, a_collision_problem_row_alone_makes_the_key_ambiguous, head_sha_reads_the_commit_of_a_checkout, a_relative_git_root_is_served, plus the Task 1 tests).
Mutation check of the relative-path test: with `std::path::absolute` replaced by the path as is, `a_relative_git_root_is_served` FAILED (panicked at the open); restored, passes.
Before commit: `cargo test --lib derived::` -> `test result: ok. 493 passed; 0 failed; 6 ignored`. Only warning: `field conn is never read` (expected, used by Task 4). `cargo fmt --check` clean (commit hook rustfmt passed).

## Concerns
- The brief says the `problem` table holds a `key_collision`. In the real index the problem kind is `duplicate_key`; `key_collision` is only an edge kind (build.rs:1213, problem_row at build.rs:1303). `lookup` therefore checks `kind = 'duplicate_key'`. Because both colliding documents keep their rows, the two-holder check alone also detects it; the problem check is a second signal, covered by `a_collision_problem_row_alone_makes_the_key_ambiguous`.
- `lookup` does not trim or lowercase; `Key::parse` is the caller's job.
- Main checkout check: `git -C /home/marius/work/claude/codescout status --short` shows only the two untracked frictions files.

## Fix round 1
- Important: `lookup` now resolves a token as the home resolver does. Candidates = documents with `rel_path` of the keyed document OR `owner_key = key` that define the token in `entry`, each document counted once (GROUP BY). 0 = `NoToken`, 1 = `Found`, 2+ = new `Lookup::AmbiguousToken`. Key checks unchanged and first. Fixture shape probed first: `docs/frictions/README.md` gets key `frictions`, `owner_key` NULL; its sibling files get their stem as key and `owner_key = 'frictions'`.
- Covering tests: a_token_defined_only_in_an_owned_document_is_found, a_token_in_two_owned_documents_is_ambiguous, a_token_in_the_keyed_document_and_an_owned_one_is_ambiguous, a_token_of_a_document_owned_by_another_key_is_no_token (plus the earlier keyed-only tests, unchanged).
- RED: with the variant added and the old query, `cargo test --lib derived::foreign` -> 3 FAILED (owned-only found, two owned ambiguous, keyed+owned ambiguous); before that, compile error for the missing `AmbiguousToken`.
- GREEN: `scripts/with-slot.sh cargo test --lib derived::foreign` -> `test result: ok. 20 passed; 0 failed`; `scripts/with-slot.sh cargo test --lib derived::` -> `test result: ok. 497 passed; 0 failed; 6 ignored`.
- Minor 2: `a_relative_git_root_is_served` is `#[serial_test::serial]`, as `agent::tests::new_with_relative_path_canonicalizes_home_root` is.
- Minor 3: the test module's own `head_sha` helper is gone; tests use `super::head_sha(&root).unwrap()`.
- Module doc sentence about a second read untouched.
