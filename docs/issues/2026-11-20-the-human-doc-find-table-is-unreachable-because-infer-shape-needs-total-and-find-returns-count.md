---
status: open
opened: 2026-11-20
closed:
severity: low
owner: marius
related: []
tags:
- cluster/declared-not-wired
kind: bug
---

# BUG: the human `codescout doc find` table is unreachable, because `infer_shape` needs a top-level `total` and `find` returns `count`

## Summary
`codescout doc find` without `--json` prints the raw JSON of the answer, not the table that `write_find_table` renders. The shape inferrer (`infer_shape`) recognises a find result by the keys `items` and `total`, and `find` answers `{count, items, scope, hints, catalog?}` with `total` only nested inside `catalog`. The `Shape::FindResult` branch and `write_find_table` are dead code for every real answer; only a unit test, which builds `{items, total}` by hand, reaches them. Found in the whole-branch review of plan E4c-1; it predates that plan.

## Class fit
A capability is declared (a shape, a match arm, a renderer, a unit test that passes) and no call site in production produces the input that connects them: the key the inferrer waits for is never in the answer. Every piece is individually correct, and the test passes in isolation because it supplies the shape by hand, which is the class's own description. It differs from the class's other members in that the declared input was written from an assumed answer shape (a hand-built `{items, total}`), and the real answer was never compared with it.

## Symptom (Effect)
`codescout doc find` on a catalog with documents prints pretty JSON (`{`, `"count": N`, `"items": [...]`, ...) where the code and its test promise a table of `id`, `kind`, `status` and `title`. The manual says the same as the code's promise: `docs/manual/src/concepts/artifact-cli.md` has a command headed `# Pretty table (default)` for `codescout doc find --kind tracker --status active`.

## Reproduction
Commit `7f682eb63` on `feat/e4c-consumers-20261119`. `codescout doc find` (any repository or catalog with at least one document) and read the first line of stdout: `{`. The unit-level reproduction is under Root cause (no checkout needs to run the binary).

## Environment
Linux 7.2 zen, rustc 1.99.1, codescout 0.15.0.

## Root cause
Mechanism: `infer_shape` returns `Shape::FindResult` only when the object has the keys `items` and `total` (`src/cli/format.rs:61-63`). `find` builds its answer as `{"count": items.len(), "items": ..., "scope": ..., "hints": ...}` (`src/librarian/tools/find.rs:1494-1499`), and adds `catalog` (`response["catalog"] = cat_val`, `:1500-1502`) whose `total` is nested (`:1120` for the old catalog; `src/librarian/tools/find_derived.rs:111` for the derived index). No path of `find` puts `total` at the top level. `write_value` therefore reaches `Shape::Unknown` and `fallback_json` (`format.rs:118-130`). The match arm `Shape::FindResult => write_find_table(...)` (`format.rs:120`) is never taken by a real answer. The CLI does not reshape the answer in between: `run_find` prints the dispatcher's value as it is (`src/cli/doc.rs`, `run_find`, `crate::cli::format::print(&v, &output)`).

measured 2026-11-20: a throwaway unit test (not committed) in `src/cli/format.rs` ran `infer_shape` and `write_value` on a find-shaped value, `{"count": 1, "items": [{"id": "0123456789abcdef", "kind": "spec", "status": "draft", "title": "T"}], "scope": {}, "hints": {}, "catalog": {"total": 1}}`. `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib throwaway_find_shape -- --nocapture` printed:

```
THROWAWAY infer_shape(find-shaped) is FindResult: false
THROWAWAY human output: {
```

## Evidence
The command and output are in Root cause. The tests that reach the branch build `{items, total}` by hand: `infer_shape_recognises_find_result` (`src/cli/format.rs`, value `{"items": [{"id":"a"}], "total": 1}`) and `pretty_find_result_renders_table_with_id_kind_status_title` (same file, a value with `"total": 2`). `write_find_table` also reads a top-level `total` to print a "more rows" line (`format.rs:215`), which no real answer has either.

## Hypotheses tried
1. **Hypothesis:** the CLI unwraps or renames the answer before printing. **Test:** read `run_find` in `src/cli/doc.rs`. **Verdict:** rejected; it prints the value `via_artifact` returned.

## Fix
Not started. Make `infer_shape` recognise the find answer by what it has (`items` and `count`, after the stale-list and event-list checks that already come first), and make `write_find_table` read the truncation from `count` and the `catalog` block, or stop promising a table. A test must then build its input from a real `find` answer, not by hand. The decision whether a human table is wanted is the operator's.

## Tests added
None. A regression test would feed `write_value` the `find` answer of a real call (or the exact shape above) and expect the table.

## Workarounds
Use `--json`, which prints the answer in full and is what every script should read (`find --json` returns `{items, count, scope, hints, catalog?}`).

## Resume
Decide whether the human table is wanted. If yes: change `infer_shape` (`src/cli/format.rs:61`) to accept `items` + `count`, build `pretty_find_result_renders_table_with_id_kind_status_title` from the `find` answer's real keys, and run `cargo test --lib cli::format`. If no: delete the branch, `write_find_table` and the two tests, and change the `# Pretty table (default)` comment in `docs/manual/src/concepts/artifact-cli.md`.

## References
- `src/cli/format.rs:61-63`, `:118-130`, `:215`; `src/librarian/tools/find.rs:1494-1502`, `:1120`; `src/librarian/tools/find_derived.rs:111`; `src/cli/doc.rs` (`run_find`).
- Whole-branch review of E4c-1, `.superpowers/sdd/2026-11-19-artifact-identity-plan-e4c1-expand-keys-and-cli/final-fix-wave-findings.md` (M9).
