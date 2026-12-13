# Task 2 report: one parser everywhere; section edits keep the next marker

Status: DONE.

## Changes
- `build.rs`: deleted the private `extract_surface`; `#[allow(dead_code)] #[path = "src/markdown/prompt_markers.rs"] mod prompt_markers;` (comment says why); `emit_prompt_surfaces` writes `strip_segment_markers(extract_surface(..))`; prints `cargo:rerun-if-changed=src/markdown/prompt_markers.rs`; module doc updated.
- `src/prompts/source.rs`: deleted its `extract_surface`, now `pub use crate::markdown::prompt_markers::extract_surface;`; the two `*_byte_for_byte` tests compare through `strip_segment_markers`.
- `src/markdown/section_edit.rs`: deleted `extract_surface_markers`; `find_lost_surface_markers` uses `prompt_markers::marker_lines` (now covers `@seg`); `compute_section_end` backs off over a run of `@seg` lines directly before the heading where the section stops (new helper `is_seg_marker_line`, never backs off below the section's own body start).
- `tests/build_rs_reads_its_own_tree.rs`: `write_probe_crate` also writes `src/markdown/prompt_markers.rs` (copy via `include_str!`).
- `tests/test_build_git_dirty.py`: the cargo fixture (`test_cargo_incremental_metadata*`) failed to compile build.rs without the module, so setUp now also writes `src/markdown/prompt_markers.rs` into the fixture repo (not added to SOURCE_PATHS).
- `src/tools/markdown/tests.rs`: 3 new tests.

## TDD
RED (`cargo nextest run --lib seg_marker`): 3 run, 0 passed, 3 failed (marker swallowed into section A; insert landed after the marker; gate did not know `@seg`).
GREEN: 3 passed.

## Verification
- `--lib -E 'seg_marker | surface_markers | byte_for_byte | prompt_markers | section_edit | markdown::tests'`: 221 passed.
- `--test build_rs_reads_its_own_tree --test packaged_includes`: 13 passed.
- `pytest tests/test_build_git_dirty.py`: 29 passed (2 failed before the fixture change).
- `cargo clippy --workspace --all-targets --features local-embed -- -D warnings` and with `--no-default-features`: clean (build script included; the `#[allow(dead_code)]` on the `mod` line suffices).
- rustfmt run on the touched Rust files. Full gate not run (Task 8).

## Concerns
- `src/prompts/README.md` L15/L56 still cite `src/prompts/source.rs::extract_surface` (still resolves through the re-export); a stale remark in `src/tools/run_command/attribution.rs:578` calls build.rs's `extract_surface` "hand-copied". Both left untouched (README is a prompt-surface doc; the attribution comment is out of scope).
- `heading_text` in the anchor reader unchanged, per the spec.

## Fix round 1: insert_before and remove treat a @seg run as the start of its section

Finding: `insert_before` and `remove` on section N+1 split a `@seg` run from its heading.

Fix (`src/markdown/section_edit.rs`): one helper `seg_run_start(lines, floor, idx)` gives the first line of the `@seg` run directly before `idx`. `compute_section_end` (end side) calls it with `floor = start_idx`; `insert_before` and `remove` (start side) call it with the target heading's line and `floor = 0`. `insert_before` takes its blank-line separation from the run start. `replace` is unchanged (keeps the heading, so the run stays). A blank line between marker and heading ends the run.

Tests (`src/tools/markdown/tests.rs`), written first:
- `insert_before_lands_before_the_seg_marker_of_its_anchor`, `insert_after_and_insert_before_agree_on_a_seg_boundary`, `remove_takes_the_seg_marker_run_of_the_removed_section`: RED before the fix (3 failed, 6 passed of 9 run).
- `a_seg_marker_split_from_its_heading_by_a_blank_line_is_not_a_run`, `a_document_without_markers_edits_as_before`, `replace_leaves_the_marker_run_before_its_own_heading_alone`: pass before and after (they pin existing behaviour).

GREEN: `scripts/with-slot.sh cargo nextest run --lib -E 'test(seg_marker) | test(surface_markers) | test(section) | test(insert_before) | test(remove) | test(seg_boundary) | test(a_seg_marker_split) | test(a_document_without_markers) | test(replace_leaves_the_marker_run)'` -> `529 tests run: 529 passed`. Wider `test(markdown) | test(prompt)` -> `652 passed`.
Clippy: `cargo clippy --lib --tests -- -D warnings` and with `--features local-embed`: clean.
