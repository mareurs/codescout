# Fix wave report: Prompt Surface Segments

Commits (BASE cecdf11df):
- ebe72cc4f fix(prompts): guard covers doc:// pages and marker typos, scope test reads its scope, digits in name wording (I1, M4, M5, M6, M7, M11)
- 15e6ed999 fix(scripts): probe_guide_section_use counts no byte of a @seg marker line (I2)
- a docs commit: context-map entries amended and reaffirmed, graph spec line refs and anchors (I3)
- a docs commit: segment spec and plan re-hash `parse_target` (the M11 wording change drifted both anchors)

## I1 doc://librarian-guide
- `holds_seg_marker` moved to a `#[cfg(test)] pub(crate)` fn at module level of `src/prompts/mod.rs`; `server::tests::static_doc_sources_hold_no_seg_marker` (next to `static_doc_sources_all_readable`) checks every `static_doc_sources()` text, with a synthetic marked `DocSource` that must be reported.
- RED: mutation, `doc://librarian-guide` content changed from `stripped!(include_str!(..))` to raw `include_str!` -> test failed naming `doc://librarian-guide`; restored. GREEN after.
- README: the "guards every shipped text" sentence now lists the guarded texts and both guard tests.

## I2 probe
- `scripts/probe_guide_section_use.py`: `is_seg_marker` (local copy of `scripts/marker-only-diff.py`'s rule; the file name has a dash so it is not importable) and `current_section_bytes` skips marker lines (before the fence check, as the Rust parser is fence-blind).
- Tests in `tests/test_probe_section_signatures.py::SectionBytesIgnoreSegMarkers` (marker adds 0 bytes, no section shift incl. CRLF/indented/in-fence markers; near-miss lines still count; every live guide measures as its marker-stripped text).
- RED: 1 failure (7 != 50 preamble bytes) + 1 AttributeError before the change; GREEN 17/17, other probe tests pass.

## M4 near-misses
- `seg_near_misses` + `no_segmented_text_holds_a_seg_near_miss`; `holds_seg_marker` = any `<!--` followed (after whitespace) by `@seg`. Synthetic test `a_seg_near_miss_is_reported_and_a_marker_is_not` (four typo shapes, plus an inline quote that is not flagged). RED with stubs, GREEN after.

## M5 README
- Segments/Anchor bullet: heading or whole-file anchors hash the raw text incl. the next `@seg` line, re-anchor in the same commit, prefer `path.md#@segment`; Editing bullet: `read_file heading=` and anchor reader (`parse_all_headings` end_line = line before next heading; `anchor heading_text` likewise) attribute a marker run to the previous section, section edit actions to the next.

## M6 scope
- `surface_names(SOURCE)` (synthetic test + real) and `src/prompts/*.md` minus `OUT_OF_SCOPE = [source.md, README.md, memory-templates.md]` (commented), plus guides dir. RED: stub gave "segmented and not in scope" x2; mutation with a temp `src/prompts/zz-new.md` failed with "zz-new.md is in scope and has no segments" (file removed). Synthetic red cases kept.

## M7 labels
- `prompt_file!(include_str!("guides/x.md"))` macro (`$mac:ident ! ($path:literal)`): label = `concat!("src/prompts/", $path)`, text = `$mac!($path)`. The `include_str!` literal stays at each call site; the macro body holds no `include_str!` token. `--test packaged_includes` 12/12 pass.

## M11
- `SegmentError::BadName` and anchor `BadForm`: "lowercase letters and digits, words joined by `-`". No test asserted the old wording.

## I3 final outputs
- Context-map entries: both read against the new code; claims hold (guide bodies are the pre-marker bytes; `LazyLock<String>` openers read via `as_str()`); amended with a sentence on `stripped!`/`strip_segment_markers` and refreshed stale lines (mod.rs 537/757 -> 557/785, 740/744/751 -> 760/764/775, grep.rs 153 -> 159); reaffirmed with reasons.
  `codescout box context-engineering/context-map check` -> `no findings.`
- Graph spec `2026-12-13-prompt-engineering-graph-design.md`: statements still true (segment form exists; template readme change only adds `--anchor path.md#@segment`); cited lines refreshed (anchor/mod.rs:122 -> :144, prepare.rs:87 -> :99); `codescout anchors <spec> --reaffirm` -> all four `fresh`.
- The segments spec and plan anchored `parse_target`, which my M11 edit changed; their text is design-time and still true; re-hashed (fresh).

## Checks run
- nextest `--lib --no-default-features`: prompts::, prompt_markers, anchor, static_doc_sources, markdown:: -> 858/858; final prompts/prompt_markers/anchor/doc filter 578/578; `--test packaged_includes` 12/12; python probe/census tests OK.
- clippy `--workspace --all-targets` with `--features local-embed` and with `--no-default-features`, `-D warnings`: clean (run before the rustfmt pass, which changed layout only). `./bundled/fmt-mine.sh --check` clean (the script refused to format `src/prompts/mod.rs` because no write record exists; formatted with `rustfmt --edition 2021 --config skip_children=true -- src/prompts/mod.rs`, the file's only dirty content was mine).
- Gate not run (controller does).

## Concerns
- During the first test run a stray `src/prompts/guides/t.md` (written by my own Python test into the live guides dir through a wrong order of `GUIDE_DIR` swaps) failed two Rust tests; removed and the test fixed before any commit.
- Peer-modified files left untouched (memories, docs/issues, zz-probe, fixtures).
