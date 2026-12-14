# Task 2 report: the build assembles every segmented file; the code reads only the assembled files

Status: DONE_WITH_CONCERNS (two small out-of-list edits, see Concerns).

## Implemented

- `build.rs`: `#[path]` includes `src/markdown/prompt_assembly.rs`. `emit_prompt_surfaces` assembles `source.md` before slicing; every other `PROMPT_SOURCES` file is assembled, stripped of `@seg` lines and written to `OUT_DIR/prompts/<path below src/prompts/>`. An `AssemblyError` panics with `assemble <path>: <Display>`. `rerun-if-changed`: the 6 literals of the brief, plus `BOX_TEXT_DIR` when it exists, else its `Path::parent` (`docs/boxes/context-engineering/composition`). The folder literal lives once, in `BOX_TEXT_DIR`. Verified: a second `cargo build` is `Finished` in 0.16 s, no rerun.
- `src/prompts/mod.rs`: `assembled!` (+ `pub(crate) use`) replaces `stripped!` and all 18 `stripped!(include_str!(..))` sites and the 2 `strip_segment_markers(include_str!(..))` sites (`SUBAGENT_OPENING_BODY`, `REMINDER_OPENING_BODY`), in code and tests. `stripped!`, its test and the now-unused `strip_segment_markers` import are deleted. The `segmented()` helper still reads raw files.
- `src/server.rs`: `static_doc_sources` uses `assembled!("guides/librarian.md")`; the test is renamed `static_doc_sources_hold_no_prompt_marker` and rejects a `@seg` marker or a `<!-- @box -->` line (it checks both marker kinds can fail).
- `src/prompts/source.rs`: the two `the_build_script_writes_*` tests compare `strip_segment_markers(extract_surface(assemble(SOURCE, files_dir), NAME))` via a `built_slice` helper.
- `src/prompts/surface_dump.rs` (new, `#[cfg(test)] mod surface_dump;`): ignored `dump_every_shipped_surface` (doc comment: a step tool; no asserts without `PROMPT_SURFACE_DUMP`) and `every_assembled_guide_equals_its_source_assembled_at_test_time`. The dump reads the 3 internal guides with `assembled!` after the change (`stripped!(include_str!)` before it).

## TDD

RED: `scripts/with-slot.sh cargo test --lib -- surface_dump server::tests::static_doc_sources prompts::source`
-> `every_assembled_guide_equals_..._at_test_time ... FAILED: build.rs wrote no .../out/prompts/workspace_onboarding_prompt.md: No such file or directory`; the other 5 passed (as the brief expects).
GREEN: same command -> `6 passed; 0 failed; 1 ignored`.

## Dump evidence

Scratch: `/home/marius/.cache/cc-tmp/claude-1000/-home-marius-work-claude-codescout/475155e2-5664-42bc-ae5e-c201e7800a13/scratchpad/t2`
- before (unchanged code): `PROMPT_SURFACE_DUMP=$S/before scripts/with-slot.sh cargo test --lib -- surface_dump --ignored` -> 15 files.
- after: same with `$S/after` -> 15 files.
- `diff -r $S/before $S/after` -> no output, exit 0. Byte-neutral.

## Other verification

- `cargo test --lib prompts`: 202 passed, 0 failed, 1 ignored (the dump).
- `cargo test --lib server::tests::static_doc_sources`: 2 passed.
- `cargo test --test build_rs_reads_its_own_tree --test packaged_includes`: 1 + 12 passed.
- `cargo test --lib -- librarian::code_refs audit_doc_refs`: 214 passed.
- `cargo clippy --lib --tests -- -D warnings`: clean. `cargo build`: clean, build script runs. `rustfmt --check` on all touched files: clean (`./bundled/fmt-mine.sh` refused: shared-checkout peer-write guard; I ran rustfmt directly on my own files, and git shows only my files changed).

## Files changed

`build.rs`, `src/prompts/mod.rs`, `src/prompts/source.rs`, `src/prompts/surface_dump.rs` (new), `src/server.rs`, plus two out-of-list files (below): `tests/build_rs_reads_its_own_tree.rs`, `src/prompts/README.md`.

## Self-review / concerns

1. `tests/build_rs_reads_its_own_tree.rs` would have broken (its probe crate holds only `prompt_markers.rs` and `source.md`; the new build.rs needs `prompt_assembly.rs` and all 14 sources). I fixed it: copies `prompt_assembly.rs`, creates every `PROMPT_SOURCES` file (empty, via `codescout::markdown::prompt_assembly::PROMPT_SOURCES`). Passes.
2. `src/prompts/README.md` line 40 named `stripped!` and the old test name; updated to `assembled!` / `static_doc_sources_hold_no_prompt_marker`.
3. Not touched: `scripts/probe_guide_section_use.py:512` has a comment naming `stripped!` (scripts have template copies; left alone). `scripts/audit-doc-refs-baseline.txt` untouched; audit tests pass.
4. The old `stripped!` doc said the `include_str!` literal at the call site is what `code_refs.rs::read_by_a_program` and `tests/packaged_includes.rs` read. After this change the guide call sites are `assembled!("guides/x.md")`, so no `include_str!("guides/..")` literal remains in the crate; both scanners' tests still pass. I dropped the claim from the macro doc. If the plan's later "scanners" step expects the macro form, that is for that task.
5. `no_shipped_guide_text_holds_a_seg_marker` (mod.rs) checks `@seg` only, not `@box`; the brief asked for the widening in `server.rs` only, so I left it.
