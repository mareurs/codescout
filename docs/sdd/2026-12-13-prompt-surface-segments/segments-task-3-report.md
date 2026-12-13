# Task 3 report — guides stripped at run time; marker-only diff check

Commit: 9b8f267fa `refactor(prompts): guides are stripped of @seg lines once at run time; marker-only diff check`

## Done
- `src/prompts/mod.rs`: `macro_rules! stripped` (+ `pub(crate) use stripped`), each call site its own `static LazyLock<String>`. `topic_body` (7 arms), `load_prompt`'s workspace onboarding read (the `RAW_WORKSPACE_ONBOARDING_PROMPT` const is gone), and all 12 test `include_str!` reads of guides wrapped. `SUBAGENT_OPENING_BODY` / `REMINDER_OPENING_BODY` are `pub static LazyLock<String>`; callers use `.as_str()` (guide_emit.rs: subagent; reminder uses `.trim_end()` through deref).
- `src/server.rs` (doc://librarian-guide): `crate::prompts::stripped!(include_str!(...))`.
- Tests in mod.rs: `SEGMENTED` (empty), `every_segmented_text_is_covered`, `no_shipped_guide_text_holds_a_seg_marker` (all GUIDE_TOPICS, both opener bodies, SERVER_INSTRUCTIONS, both onboarding prompts), plus `stripped_removes_a_seg_marker_from_the_text_it_wraps` (teeth: the wrapper strips a synthetic marker).
- `scripts/marker-only-diff.py` (exit 0 / 1 listing `path: -line|+line` / 2 untracked, unknown or no path; diff header lines are tracked by state so a removed line starting `--` is not mistaken for a header) and `tests/test_marker_only_diff.py` (12 tests).

## RED / GREEN
- RED: pytest 10 failed / 2 passed (script missing). Rust: lib test build failed (`stripped!` undefined, `.as_str()` on `&str` unstable `str_as_str`).
- GREEN: pytest 12 passed; `nextest --lib prompts:: guide_emit` 219 passed; `--test packaged_includes` 12 passed; code_refs filter 16 passed; clippy (local-embed and no-default-features, -D warnings) clean; `fmt-mine.sh --check` clean (fmt-mine's write mode refuses unowned paths, so I applied the rustfmt diff by hand).

## Reads NOT wrapped (reason)
- Tests reading in-scope files from disk by path, not `include_str!`: mod.rs `no_advertising_text_names_a_non_public_guide` (reads guide-subagent/reminder/workspace_onboarding_prompt.md raw), the dir walks at `src/prompts/guides` (~L3501, ~L3874 pre-edit), `tests/doc_tool_refs.rs:446`, audit_doc_refs globs. They scan source text, not shipped bytes; a marker comment cannot create a false pass for what they check. Task 5 may revisit if one trips.
- `src/engines/mod.rs:107` is a doc comment; the `CompiledGuides` corpus and `guide_index.rs` read through `topic_body`, so they are covered.
- Non-guide includes (memory-templates.md, shape_census.txt, PROGRESSIVE_DISCOVERABILITY.md) are out of scope.

## Concerns
- None blocking. Full gate not run (per instructions). `tests/fixtures/rust-library/.gitignore` and other peer files left untouched.

## Fix round 1 (marker-only-diff cannot pass a changed line)

Tests first: 14 new tests added to tests/test_marker_only_diff.py; RED = `11 failed, 15 passed`
(binary, 5 line-separator subtests, nameless marker, textconv, color.diff, color.ui, noprefix).

Fixes in scripts/marker-only-diff.py:
- Command is now `git -c color.ui=never -c color.diff=never -c core.quotepath=off -c diff.external= diff -U0 --no-color --no-ext-diff --no-textconv --no-renames --src-prefix=a/ --dst-prefix=b/ HEAD -- <paths>`. Tests set `color.ui=always`, `color.diff=always`, a textconv driver (`tr a-z x`) and `diff.noprefix=true`; each changed word exits 1.
- Marker rule: trimmed line, slice `<!-- @seg ` first, then require ` -->` on the remainder, so `<!-- @seg -->` is not a marker (exit 1). `<!-- @seg a b -->` IS a marker, as Rust `classify` calls it (bad name is `segments()`'s job); stated in the docstring and pinned by a test. Trim uses Rust's White_Space set, not Python `strip()` (which also strips \x1c-\x1f); test: `\x1c<!-- @seg a -->` exits 1.
- `diff.split("\n")` instead of `splitlines()`; test over U+2028, \x0b, \x0c, \x1c, \x85 injected after a marker exits 1.
- A `Binary files ...`/`GIT binary patch` header line is an offence (`path: !Binary files ...`, exit 1); test appends a NUL byte.

GREEN: `python3 -m pytest tests/test_marker_only_diff.py -q` -> `21 passed, 5 subtests passed`. No Rust changes.
