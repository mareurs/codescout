---
kind: entry
status: fixed
title: the human `codescout doc find` table is unreachable, because `infer_shape` needs a top-level `total` and `find` returns `count`
closed: 2026-12-08
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-07 open -> done codescout:932ac8e9-8d09-4045-a04b-882f544e2e6a'
- '2026-12-08 done -> fixed codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
severity: low
status_since: 2026-12-08
---

## Summary
`codescout doc find` without `--json` prints the raw JSON of the answer, not the table that `write_find_table` renders. The shape inferrer (`infer_shape`) recognises a find result by the keys `items` and `total`, and `find` answers `{count, items, scope, hints, catalog?}` with `total` only nested inside `catalog`. The `Shape::FindResult` branch and `write_find_table` are dead code for every real answer; only a unit test, which builds `{items, total}` by hand, reaches them. Found in the whole-branch review of plan E4c-1; it predates that plan.

## Symptom (Effect)
`codescout doc find` on a catalog with documents prints pretty JSON (`{`, `"count": N`, `"items": [...]`, ...) where the code and its test promise a table of `id`, `kind`, `status` and `title`. The manual says the same as the code's promise: `docs/manual/src/concepts/artifact-cli.md` has a command headed `# Pretty table (default)` for `codescout doc find --kind tracker --status active`.

## Reproduction
Commit `7f682eb63` on `feat/e4c-consumers-20261119`. `codescout doc find` (any repository or catalog with at least one document) and read the first line of stdout: `{`. The unit-level reproduction is under Root cause (no checkout needs to run the binary).

## Environment
Linux 7.2 zen, rustc 1.99.1, codescout 0.15.0.

## Root cause
Mechanism: `infer_shape` returns `Shape::FindResult` only when the object has the keys `items` and `total` (`src/cli/format.rs:61-63`). `find` builds its answer as `{"count": items.len(), "items": ..., "scope": ..., "hints": ...}` (`src/librarian/tools/find.rs:1494-1499`), and adds `catalog` (`response["catalog"] = cat_val`, `:1500-1502`) whose `total` is nested (`:1120` for the old catalog; `src/librarian/tools/find_derived.rs:111` for the derived index). No path of `find` puts `total` at the top level. `write_value` therefore reaches `Shape::Unknown` and `fallback_json` (`format.rs:118-130`). The match arm `Shape::FindResult => write_find_table(...)` (`format.rs:120`) is never taken by a real answer. The CLI does not reshape the answer in between: `run_find` prints the dispatcher's value as it is (`src/cli/doc.rs`, `run_find`, `crate::cli::format::print(&v, &output)`).

measured 2026-11-20: a throwaway unit test (not committed) in `src/cli/format.rs` ran `infer_shape` and `write_value` on a find-shaped value, `{"count": 1, "items": [{"id": "<16-hex sample id>", "kind": "spec", "status": "draft", "title": "T"}], "scope": {}, "hints": {}, "catalog": {"total": 1}}`. `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib throwaway_find_shape -- --nocapture` printed:

```
THROWAWAY infer_shape(find-shaped) is FindResult: false
THROWAWAY human output: {
```

## Evidence
The command and output are in Root cause. The tests that reach the branch build `{items, total}` by hand: `infer_shape_recognises_find_result` (`src/cli/format.rs`, value `{"items": [{"id":"a"}], "total": 1}`) and `pretty_find_result_renders_table_with_id_kind_status_title` (same file, a value with `"total": 2`). `write_find_table` also reads a top-level `total` to print a "more rows" line (`format.rs:215`), which no real answer has either.

## Hypotheses tried
1. **Hypothesis:** the CLI unwraps or renames the answer before printing. **Test:** read `run_find` in `src/cli/doc.rs`. **Verdict:** rejected; it prints the value `via_artifact` returned.

## Fix
Done 2026-12-07 (operator chose the table). `infer_shape` recognises a find answer by `items` (an array), `count` and a `scope` object, after the event-list check; `scope` keeps an empty event list (`{items, count, truncated}`) out. `write_find_table` counts the rest from `hints.more_in_scope` ("N more match"; it counts past `offset + count`, so it is not a total), prints a partial `semantic_coverage` line, sizes and cuts columns by chars (a byte cut of the title panicked on a multi-byte char), and heads the first column `id/key`. Original plan: Make `infer_shape` recognise the find answer by what it has (`items` and `count`, after the stale-list and event-list checks that already come first), and make `write_find_table` read the truncation from `count` and the `catalog` block, or stop promising a table. A test must then build its input from a real `find` answer, not by hand. The decision whether a human table is wanted is the operator's.

## Tests added
- `the_cli_renders_a_real_find_answer_as_the_table` (`src/librarian/tools/find_derived_tests.rs`): a real `doc(find)` on an opted-in temp checkout, `limit: 1` of 2, rendered by `write_value` without `--json`: table header, no JSON, `1 more match`.
- `infer_shape_recognises_find_result` (rebuilt on the real keys; `{items, total}` is now `Unknown`, an empty event list is not a find result) and `the_human_find_table_counts_the_rest_from_more_in_scope_and_cuts_titles_by_char` (`src/cli/format.rs`).

## Workarounds
Use `--json`, which prints the answer in full and is what every script should read (`find --json` returns `{items, count, scope, hints, catalog?}`).

## Resume
Decide whether the human table is wanted. If yes: change `infer_shape` (`src/cli/format.rs:61`) to accept `items` + `count`, build `pretty_find_result_renders_table_with_id_kind_status_title` from the `find` answer's real keys, and run `cargo test --lib cli::format`. If no: delete the branch, `write_find_table` and the two tests, and change the `# Pretty table (default)` comment in `docs/manual/src/concepts/artifact-cli.md`.

## References
- `src/cli/format.rs:61-63`, `:118-130`, `:215`; `src/librarian/tools/find.rs:1494-1502`, `:1120`; `src/librarian/tools/find_derived.rs:111`; `src/cli/doc.rs` (`run_find`).
- Whole-branch review of E4c-1, `.superpowers/sdd/2026-11-19-artifact-identity-plan-e4c1-expand-keys-and-cli/final-fix-wave-findings.md` (M9).

## Closed

Verified 2026-12-08: the fix commits (ca95a91de, d95fa22ee) are in HEAD and the test the_cli_renders_a_real_find_answer_as_the_table passes.
