# Task 8a report

Each item was checked against the code first. The line numbers moved little.

1. Namespace law for `@heading` (`src/librarian/lifecycle/anchor/mod.rs`).
   - The `BadForm` text for a `#@...` fragment now ends with "a heading whose text starts with `@` cannot be anchored by name (anchor the whole file with `<path>`)".
   - The `SegmentNotFound` Display says the same in one parenthesis. The `parse_target` doc names the rule.
   - Test: `the_refusals_of_an_at_fragment_say_a_heading_starting_with_at_cannot_be_anchored_by_name`.
   - RED: it failed before the fix (anchor run, 1 failed). GREEN after.
2. Gate wording (`src/markdown/section_edit.rs`).
   - The message now says "would drop N prompt marker(s)". The comments at the replace arm and the `perform_section_edit_ext` doc name `@surface`, `@end` and `@seg`.
   - Tests in `src/tools/markdown/tests.rs`: `replace_refuses_when_surface_markers_would_be_dropped` and `replace_refuses_when_a_seg_marker_would_be_dropped` now assert "prompt marker(s)".
   - RED: both failed before the fix. GREEN after.
3. One `@seg` line rule.
   - `pub fn is_seg_marker_line` is in `src/markdown/prompt_markers.rs`. It is `matches!(classify(line), Some(Marker::Seg(_)))`, std only.
   - `strip_segment_markers` uses it. The private `is_seg` closure and the duplicate in `section_edit.rs` are deleted. `seg_run_start` calls `prompt_markers::is_seg_marker_line`.
   - Answers are the same as before: any name counts, including a bad one, and `<!-- @seg -->` is not a marker.
   - Test: `is_seg_marker_line_is_a_seg_line_of_any_name_and_nothing_else`.
   - RED: the first test run happened after the function existed. Within one session the function was written after the test, and the old behaviour is pinned by the unchanged strip and seg-run tests, which stayed green.
4. Byte tests (`src/prompts/source.rs`).
   - They compare the `OUT_DIR` consts `SERVER_INSTRUCTIONS` and `RAW_ONBOARDING_PROMPT` (written by `build.rs`) with `strip_segment_markers(extract_surface(SOURCE, name))` recomputed at test time. This was the same comparison as before commit 0790774b3, plus the strip.
   - It is independent of the test-time call. It fails if `build.rs` stops stripping `@seg` lines, reads another source, or stops extracting. So the tests have a real job and were not deleted.
   - I renamed them to `the_build_script_writes_the_server_instructions_slice_with_seg_markers_stripped` and `the_build_script_writes_the_onboarding_slice_with_seg_markers_stripped`. The failure messages are reworded, and a comment says what they pin and that the snapshot tests guard the shipped bytes.
5. Anchor and gate tests.
   - (a) `a_segment_ends_at_an_end_marker_or_at_a_surface_marker`, in the anchor tests (two surfaces closed by `@end`, and a segment closed by `@surface`).
   - (b) `a_spaced_at_fragment_is_the_segment_and_a_second_hash_is_a_bad_form`: `a.md# @x` becomes `a.md#@x`, and `a.md#@x#y` is `BadForm`.
   - (c) `removing_or_renaming_an_anchored_segment_warns_and_names_the_segment` in `src/cli/anchor_gate.rs`. It uses the existing git harness.
   - (a) and (b) passed at once. They pin behaviour that already worked.
   - (c) RED: with the `SegmentNotFound` arm deleted the test failed. With the arm restored it passed.
6. Uniqueness across `source.md` (`src/prompts/mod.rs` tests).
   - `a_segment_name_is_unique_over_the_whole_source_md` uses the helper `ambiguous_segment_names`. It collects names from `marker_lines` and asks `segment_text` over the whole text.
   - The test asserts the helper catches a synthetic duplicate across two surfaces, and that the real `source.md` has none.
   - RED: with a stub helper, the synthetic-duplicate assertion failed. GREEN with the real helper.
7. Stale comment and test name.
   - `src/tools/run_command/attribution.rs` no longer calls `extract_surface` hand-copied. It says the shared parser replaced it.
   - `extract_surface_markers_ignores_marker_shaped_text_in_prose` is now `replace_gate_ignores_marker_shaped_text_in_prose`. No other file referenced the old name.
   - `src/prompts/README.md` is untouched.

Checks:
- Tests: `cargo nextest run --lib anchor prompt_markers markdown section prompts:: cli:: source` gave 3057 passed, 0 failed. This includes the `prompt_surfaces_*_snapshot` tests.
- Clippy: `cargo clippy --workspace --all-targets` with `--features local-embed` and with `--no-default-features`, both with `-D warnings`, are clean.
- `./bundled/fmt-mine.sh --check` is clean. I formatted the three files it named with `rustfmt --edition 2021 --config skip_children=true`.
- No prompt `.md` file changed.
- I did not run the full gate.
