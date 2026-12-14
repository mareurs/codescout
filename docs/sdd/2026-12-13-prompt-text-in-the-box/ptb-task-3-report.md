# Task 3 report: the gate checks and the package entry

## Implemented
- `tests/prompt_text_in_the_box.rs` (new): `box_text_left_in_source`, `box_pairing`, `duplicate_segment_names` as pure functions over `&[(String, String)]`, 8 synthetic tests named in the brief (plus `check_2_passes_a_matched_pair`), and `the_checkout_passes_all_three_checks` (14 sources, each with at least one `@seg`; reads text files under `BOX_TEXT_DIR`, zero today).
  - Segment names come from `prompt_markers::seg_marker_name` (`prompt_markers::segments` rejects `source.md` because of its `@surface`/`@end` lines, so it cannot be used for the whole-file population or for check 3). `box_segments` from `prompt_assembly` supplies the `@box` segments. No second marker parser.
- `tests/packaged_includes.rs`: `every_file_the_build_assembles_is_packaged` (every `PROMPT_SOURCES` path and every tracked file under `BOX_TEXT_DIR/` is in `packaged_files("codescout")`).
- `Cargo.toml`: `"!docs/boxes/context-engineering/composition/files/"` in `exclude`, after `!docs/issues/_TEMPLATE.md`.

## TDD evidence
The check functions live in the test file itself (per the brief), so there is no compile-error RED for them. Evidence is instead:
- RED for the exclude: probe `docs/boxes/context-engineering/composition/files/zz-probe/probe.md` created, then `cargo package --list --allow-dirty --offline -p codescout | grep composition/files` printed nothing (only unrelated `error` matches) before the entry was added.
- First test run had 2 failing tests, both my test-data errors (a 19-char fixture that was 18; `box_segments` reports the `@seg` line, so `src/s.md:1` not `:2`). Fixed in the tests; checks unchanged.
- GREEN: `scripts/with-slot.sh cargo test --test prompt_text_in_the_box --test packaged_includes` -> 13 passed (packaged_includes) and 9 passed (prompt_text_in_the_box).
- Mutation probes (each reverted, file restored byte-identical): dropping the `#` heading skip -> `check_1_skips_headings_and_comment_lines` FAILS; dropping the comment skip -> same test FAILS; dropping the min-length rule, `>= 19` and `> 20` -> `check_1_skips_short_lines` FAILS; dropping `trim()` on the source line -> `check_1_finds_a_box_line_still_in_the_source` FAILS.

## Probe evidence for the exclude
After adding `"!docs/boxes/context-engineering/composition/files/"`:
`cargo package --list --allow-dirty --offline -p codescout | grep composition/files` ->
`docs/boxes/context-engineering/composition/files/zz-probe/probe.md`.
The directory form (first form) worked; the `**` alternative was not needed. The probe folder (`files/`) was deleted (verified: `ls` reports no such directory; `git status` shows only the 3 intended paths).

## Checks run
- clippy `--tests -- -D warnings`: clean. `rustfmt --edition 2021 --check` on both test files: clean.
- The real-checkout test passes with zero text files and 14 sources.

## Files changed
- `/home/marius/work/claude/codescout/.worktrees/prompt-text-in-the-box/tests/prompt_text_in_the_box.rs`
- `/home/marius/work/claude/codescout/.worktrees/prompt-text-in-the-box/tests/packaged_includes.rs`
- `/home/marius/work/claude/codescout/.worktrees/prompt-text-in-the-box/Cargo.toml`

## Self-review / concerns
- `shipped_exceptions()` in `packaged_includes.rs` now also returns the new `docs/boxes/.../files/` entry (it reads every `!docs/` entry). It only matters for `.py`/`.sh` embeds, which the folder never holds; harmless.
- Check 1 compares trimmed whole lines; a repeated short-but-20-char line in an unrelated source segment would be flagged, which is the intended conservative behaviour.
- `every_file_the_build_assembles_is_packaged` runs `cargo package --list` (about 0.5 s here).
- Check 3 flags any name used twice, including twice in one file.
No concerns blocking.
