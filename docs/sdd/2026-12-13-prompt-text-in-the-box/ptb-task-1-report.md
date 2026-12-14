# Task 1 report: the shared assembly module

Status: DONE

Commit: 70bb6f248 feat(prompts): one std-only assembly of @box segments from the box text files

## Implemented
- `src/markdown/prompt_assembly.rs` (new): BOX_MARKER, BOX_TEXT_DIR, PROMPT_SOURCES (14 paths), AssemblyError (+Display, Error), is_box_line, find_box_text, assemble, box_segments. std only; uses `super::prompt_markers`.
- `src/markdown/prompt_markers.rs`: `seg_marker_name` (on `classify`) + test.
- `src/markdown/mod.rs`: `pub mod prompt_assembly;`.

## Tests
`scripts/with-slot.sh cargo test --lib markdown::` -> 313 passed, 0 failed. The 9 brief tests plus `seg_marker_name_reads_the_name` pass. clippy `--lib --tests -D warnings` clean. rustfmt clean.
Extra assertions: a lone `@box` as line 1 is refused (BoxNotAlone line 1); a nonexistent files_dir is NoText.

## TDD evidence
Deviation: I wrote tests and implementation together, then ran once; there was no separate RED run. The RED state of Step 2 is a compile error (module and fn absent), so it was not demonstrated by execution. GREEN: command above.

## Self-review
- A `@box` is legal only after a `@seg` line and before a marker line or the end; `is_none_or` used (needs a recent Rust, compiled fine).
- Text files are read with `read_to_string` (UTF-8); bytes inserted verbatim, CRLF and missing trailing newline preserved.
- Leftover supersede copies give ManyTexts naming both paths (sorted).
- The test module uses `crate::markdown::prompt_markers`, which is test-only and not compiled by build.rs.

## Concerns
None. build.rs and src/prompts untouched.

## Fix round 1
Change: new `AssemblyError::NoTrailingNewline { segment }` (+ Display, enum doc comment); `assemble` refuses a text not ending in `\n` when a line follows its `@box` line. File: src/markdown/prompt_assembly.rs.
Test: `a_text_without_a_trailing_newline_before_another_line_is_refused` (before `@seg`, and before `@end`); the box-line-last test still passes unchanged.
RED: `scripts/with-slot.sh cargo test --lib markdown::prompt_assembly` -> E0599 no variant `NoTrailingNewline`.
GREEN: same command -> `test result: ok. 10 passed; 0 failed`; clippy `--lib --tests -D warnings` clean; rustfmt applied.
