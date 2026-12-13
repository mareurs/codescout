# Task 1 report: the marker parser

Commit: e15f504de `feat(prompts): one parser of prompt markers, with @seg segments`
Files: `src/markdown/prompt_markers.rs` (new), `src/markdown/mod.rs` (+`pub mod prompt_markers;`), `src/prompts/source.rs` (7 tests removed).

## RED
`scripts/with-slot.sh cargo nextest run --lib prompt_markers` with the tests and the module registered but no implementation: `error: could not compile codescout (lib test) due to 36 previous errors` (E0433/E0425, e.g. `cannot find type SegmentError in this scope`).

## GREEN
Same command after implementation: `Summary 16 tests run: 16 passed, 12984 skipped`.
After the move out of source.rs: `... prompt_markers prompts::source` -> `19 tests run: 19 passed`.
`cargo clippy --lib --tests -- -D warnings` clean. Pre-commit hook (rustfmt --check etc.) passed.

## Notes
- Tests written: the six from the brief, plus `segment_text_reports_ambiguous_names`, `marker_lines_keeps_order_and_duplicates`, `segment_names_follow_the_kebab_rule`, and the seven inline `extract_*` tests moved unchanged (16 total).
- Count discrepancy in the brief: it says "ten tests", but the named range `extract_handles_inline_string` ... `extract_requires_marker_on_its_own_line` is seven. The other three (`extracts_server_instructions_byte_for_byte`, `extracts_onboarding_prompt_byte_for_byte`, `unknown_surface_returns_none`) use `SOURCE` and `crate::prompts::*`, so they stay in `source.rs` (they still test the old `extract_surface`, which Task 2 replaces). Moving them would put `crate::` into the file build.rs includes.
- `prompt_markers.rs` uses `std` only; the only `crate::` text is in a doc comment.
- Marker rule: trimmed line; `@end` exact; `@surface NAME` / `@seg NAME` via strip_prefix/strip_suffix (no slice overlap on `<!-- @seg -->`), body must not contain `<!--`. `@seg` body is not trimmed, so `<!-- @seg a b -->` parses as name `a b` and is `BadName`.
- `segments()` checks in order: line 1 is a seg marker, bad names (first in document order), then duplicates (lines list all occurrences). Empty text -> `Uncovered { line: 1 }`.
- `segment_text()` has no coverage or name validation; it matches by exact name over the whole file.
- `extract_surface` is moved verbatim in behaviour; the old copy in `source.rs` is untouched, build.rs untouched.

## Fix round 1: segments() refuses a mid-text @end or @surface line

Finding (Important #1): `segments()` returned Ok when an `@end` or `@surface` line sat inside the text, leaving lines in no segment.

RED: new test `segments_refuse_a_mid_text_end_or_surface_marker` failed (`18 tests run: 17 passed, 1 failed`) with
`scripts/with-slot.sh cargo nextest run --lib prompt_markers`.

Fix: after the line-1 check, `segments()` finds the first `Surface` or `End` marker line and returns `Uncovered { line }` (1-indexed). Doc comments of `segments()` and `SegmentError::Uncovered` state the rule. `segment_text` is unchanged.

Tests added: `segments_refuse_a_mid_text_end_or_surface_marker` (covers the brief's (a) `@end` on line 3 -> `Uncovered{3}`, a mid-text `@surface` -> `Uncovered{3}`, and (b) `@surface` on line 1 -> `Uncovered{1}`); `segment_text_resolves_over_a_two_surface_file` ((c), still resolves `a` and `b`).

GREEN: `scripts/with-slot.sh cargo nextest run --lib prompt_markers` -> `Summary 18 tests run: 18 passed, 12977 skipped`.
`scripts/with-slot.sh cargo clippy --lib --tests -- -D warnings` -> `Finished`, no warnings.
