---
anchors:
- build.rs#emit_prompt_surfaces sha256:6ec75baa39e9ef714b1d458767743717e5d74b7c74b998dddee2d7772f963854
- src/markdown/prompt_markers.rs#extract_surface sha256:2de2f4971413dc83db5c39be2ab5a2c46162ee681135d37f9afbae652cef673e
- src/markdown/prompt_markers.rs#is_marker_line sha256:6b8db8bc77746c854d505fc805ad33fb92f38c15f6f072408f6f53d5525924ea
- src/markdown/section_edit.rs#compute_section_end sha256:325c1e587f89375d8b563f8e40c7c9959098da414263b4eeba6e45329582ff50
- src/markdown/section_edit.rs#find_lost_surface_markers sha256:92d069cf66811f13eec10a5c10a06239e048d06d66d3a6d20eefb4908dee6356
- src/librarian/lifecycle/anchor/mod.rs#parse_target sha256:aec46e39786ca2dcd7f699d02fd746f1b16041f934bd242483246e759962324f
- src/prompts/mod.rs#topic_body sha256:02c92eeca32a3d98583e66d3c41e87dcf607ee7579a5a24c7516a40c6d3e9d67
- tests/build_rs_reads_its_own_tree.rs#write_probe_crate sha256:6fc80469ed531eca2388d8ab5a877b45e157de0a5c1156c4e57df55707033585
---

# Prompt Surface Segments Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Split every in-scope prompt surface of codescout into named `<!-- @seg <name> -->` segments that are stripped before shipping, with one marker parser and a `path.md#@<segment>` anchor form.

**Architecture:** One std-only module, `src/markdown/prompt_markers.rs`, parses all prompt markers (`@surface`, `@end`, `@seg`). The crate uses it as a module; `build.rs` includes the same file with `#[path]`, so no parser copy remains. `build.rs` strips `@seg` lines from the `source.md` surfaces it already slices; guides keep their literal `include_str!("guides/…")` (the include-detection rule in `src/librarian/code_refs.rs` reads only literal paths, and an `OUT_DIR` include counts as "not read by a program") and are stripped once at run time. The anchor subsystem gains `AnchorTarget::Segment`.

**Tech Stack:** Rust (crate + `build.rs`), Python 3 for the diff check, bash.

**Spec:** `docs/superpowers/specs/2026-12-13-prompt-surface-segments-design.md` (approved 2026-12-13). Project 2, which consumes the segments: `docs/superpowers/specs/2026-12-13-prompt-engineering-graph-design.md`.

## Global Constraints

- Marker grammar: a line whose trimmed text is exactly `<!-- @seg <name> -->`. Name: `^[a-z0-9]+(-[a-z0-9]+)*$`, unique within one file. Line-anchored like `@surface` (`src/prompts/source.rs:46`); fence-blind like `@surface`.
- A segment runs from the line after its marker to the line before the next `@seg`, `<!-- @end -->` or `<!-- @surface … -->` marker, or to the end of the text.
- Full coverage: line 1 of each in-scope guide file, and line 1 of each `source.md` surface slice, is a `@seg` marker.
- Shipped bytes unchanged: a content commit adds marker lines and nothing else. **Plan deviation from the spec's hash fixture, on purpose:** a fixture of SHA-256 hashes of shipped text goes red whenever a peer session edits a prompt in this shared checkout. The check is per commit instead: `scripts/marker-only-diff.py <file>...` (Task 3) passes only when the working-tree diff against `HEAD` adds marker lines and removes or changes nothing. It is not tautological: any changed byte of text shows as a removed line.
- Scope: `src/prompts/source.md` (both surfaces), all 12 files in `src/prompts/guides/`, `src/prompts/workspace_onboarding_prompt.md`. Out: tool descriptions, `.codescout/system-prompt.md`, `memory-templates.md`, `shape_census.txt`.
- No rewording, moving or fixing of prompt text.
- `src/markdown/prompt_markers.rs` uses `std` only and never names `crate::` (build.rs compiles it).
- Commits: by path, in this shared checkout (`git add -- <paths> && git commit -m … -- <paths>`), message style `feat(prompts): …` / `refactor(prompts): …`, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Before the branch is done: `./scripts/gate.sh` green. Between tasks: the targeted `cargo nextest run` filters named in each task.

## Review Focus

1. **A marker line with trailing spaces or a CRLF ending** — it is still a marker and is stripped whole, with its line ending, leaving no blank line. Test in Task 1.
2. **A marker inside a fenced code block** (an example in a guide or the README) — it IS a marker, as `@surface` is; the README tells authors to quote an example inline, with other text on its line. Test in Task 1 pins the fence-blind rule.
3. **A `replace` or `insert_after` on section N when section N+1 opens with a `@seg` line** — the marker stays with N+1, before its heading. Tests in Task 2.
4. **`path.md#@x` where the file also has a heading `@x`** — it is a segment target now; a name that breaks the name rule (`#@`, `#@Foo`) is `BadForm`, not a heading. Tests in Task 4.
5. **A guide read anywhere other than through the stripped text** (a test's `include_str!`, `src/server.rs:3348`, the `CompiledGuides` corpus) — after Task 5 adds markers, a raw read would carry them. Task 3's test asserts that no shipped guide text contains `<!-- @seg`.

---

### Task 1: The marker parser

**Files:**
- Create: `src/markdown/prompt_markers.rs` (with its `#[cfg(test)] mod tests`)
- Modify: `src/markdown/mod.rs` (add `pub mod prompt_markers;`)

**Interfaces:**
- Produces (all `pub`, in `crate::markdown::prompt_markers`):
  - `fn is_marker_line(line: &str) -> bool` — `@surface NAME`, `@end` or `@seg NAME`, trimmed, line-anchored, the `@surface` body rule of `extract_surface_markers` (`src/markdown/section_edit.rs:29`): no `<!--` inside.
  - `fn marker_lines(text: &str) -> Vec<String>` — trimmed marker lines in order, duplicates kept.
  - `fn extract_surface<'a>(source: &'a str, surface: &str) -> Option<&'a str>` — moved verbatim from `src/prompts/source.rs:46` (raw slice, markers inside kept).
  - `fn strip_segment_markers(text: &str) -> std::borrow::Cow<'_, str>` — removes each `@seg` line with its `\n` or `\r\n`; `Cow::Borrowed` when there is none.
  - `struct Segment<'a> { pub name: &'a str, pub line: usize, pub text: &'a str }` — `line` is the 1-indexed marker line; `text` excludes the marker line.
  - `enum SegmentError { Uncovered { line: usize }, BadName { name: String, line: usize }, Duplicate { name: String, lines: Vec<usize> } }` with `Display`.
  - `fn segments(text: &str) -> Result<Vec<Segment<'_>>, SegmentError>` — the coverage check: line 1 must be a `@seg` marker (`Uncovered { line: 1 }`), every name valid, no duplicate.
  - `enum SegmentLookup { NotFound, Ambiguous(Vec<usize>) }`
  - `fn segment_text<'a>(text: &'a str, name: &str) -> Result<&'a str, SegmentLookup>` — over a whole file (both `source.md` surfaces), not only one slice.
  - `fn is_segment_name(s: &str) -> bool`

- [ ] **Step 1: Write the failing tests** in `prompt_markers.rs`:
  - `strip_removes_seg_lines_whole_lf_and_crlf`: `"<!-- @seg a -->\nx\n"` → `"x\n"`; `"<!-- @seg a -->  \r\nx\r\n"` → `"x\r\n"`; `"x\n"` → `Cow::Borrowed`.
  - `segments_cover_from_line_one`: `"<!-- @seg a -->\nA\n<!-- @seg b -->\nB\n"` → names `["a","b"]`, texts `["A\n","B\n"]`, lines `[1,3]`; `"intro\n<!-- @seg a -->\n"` → `Err(Uncovered { line: 1 })`.
  - `segments_refuse_bad_and_duplicate_names`: `@seg A`, `@seg a_b` → `BadName`; two `@seg a` → `Duplicate { lines: [1, 3] }`.
  - `segment_ends_at_end_and_surface_markers`: in `"<!-- @surface s -->\n<!-- @seg a -->\nA\n<!-- @end -->\n<!-- @surface t -->\n<!-- @seg b -->\nB\n<!-- @end -->\n"`, `segment_text(.., "a") == Ok("A\n")`, `"b" → "B\n"`, `"c" → Err(NotFound)`.
  - `a_marker_quoted_in_prose_is_not_a_marker`: ``"see `<!-- @seg a -->` here"`` → `is_marker_line` false.
  - `a_marker_inside_a_fence_is_a_marker`: in `"```\n<!-- @seg a -->\n```\n"`, `strip_segment_markers` removes the middle line (fence-blind, Review Focus 2).
  - Move the ten tests of `src/prompts/source.rs` `mod tests` that exercise `extract_surface` on inline strings (`extract_handles_inline_string` … `extract_requires_marker_on_its_own_line`) here unchanged.

- [ ] **Step 2: Run them to see them fail**

  Run: `scripts/with-slot.sh cargo nextest run --lib prompt_markers`
  Expected: compile error, module not found.

- [ ] **Step 3: Implement** the interfaces above in `src/markdown/prompt_markers.rs`, `std` only. Register the module.

- [ ] **Step 4: Run them to see them pass**

  Run: `scripts/with-slot.sh cargo nextest run --lib prompt_markers`
  Expected: all pass.

- [ ] **Step 5: Commit** `src/markdown/prompt_markers.rs src/markdown/mod.rs` — `feat(prompts): one parser of prompt markers, with @seg segments`.

### Task 2: One parser everywhere; section edits keep the next marker

**Files:**
- Modify: `build.rs` (delete `extract_surface`; add `#[path = "src/markdown/prompt_markers.rs"] mod prompt_markers;`; `emit_prompt_surfaces` writes `strip_segment_markers(extract_surface(..))` and prints `cargo:rerun-if-changed=src/markdown/prompt_markers.rs`; module doc updated: no parser copy, so the spec's "two copies agree" test is not needed)
- Modify: `tests/build_rs_reads_its_own_tree.rs` (`write_probe_crate` also writes `src/markdown/prompt_markers.rs`, a copy of the real file, since the probe compiles the real `build.rs` text in a temp tree). `tests/test_build_git_dirty.py` compiles `build.rs` at its own path, where `#[path]` resolves; it needs no change unless its run proves otherwise.
- Modify: `src/prompts/source.rs` (delete its `extract_surface`, `pub use crate::markdown::prompt_markers::extract_surface;`; the two `*_byte_for_byte` tests compare `strip_segment_markers(extract_surface(SOURCE, ..))` with the const)
- Modify: `src/markdown/section_edit.rs` (delete `extract_surface_markers`; `find_lost_surface_markers` uses `prompt_markers::marker_lines`; `compute_section_end` backs off over a run of `@seg` lines directly before the heading it stops at)
- Test: `src/tools/markdown/tests.rs` (beside `replace_refuses_when_surface_markers_would_be_dropped`, line 2323)

**Interfaces:**
- Consumes: Task 1's `extract_surface`, `strip_segment_markers`, `marker_lines`, `is_marker_line`.
- Produces: `crate::prompts::source::extract_surface` keeps its path and signature.

- [ ] **Step 1: Write the failing tests** in `src/tools/markdown/tests.rs`:
  - `replace_keeps_the_next_sections_seg_marker`: doc `"# T\n\n## A\n\na\n<!-- @seg b -->\n## B\n\nb\n"`, replace `## A` body with `"new\n"` → result still contains `"<!-- @seg b -->\n## B"`.
  - `insert_after_lands_before_the_next_sections_seg_marker`: same doc, `insert_after` `## A` end-of-section with a `## Z` section → the `## Z` text comes before `<!-- @seg b -->`.
  - `replace_refuses_when_a_seg_marker_would_be_dropped`: doc `"# T\n\n## A\n\n<!-- @seg a1 -->\nx\n<!-- @seg a2 -->\ny\n"`, replace `## A` with `"z\n"` and no `force` → refused, naming `<!-- @seg a2 -->`; with `force=true` → applied.

- [ ] **Step 2: Run them to see them fail**

  Run: `scripts/with-slot.sh cargo nextest run --lib seg_marker`
  Expected: the first two fail (marker counted in section A), the third fails (gate does not know `@seg`).

- [ ] **Step 3: Implement** the four file changes above.

- [ ] **Step 4: Run the tests and the existing guards**

  Run: `scripts/with-slot.sh cargo nextest run --lib -E 'test(seg_marker) | test(surface_markers) | test(byte_for_byte) | test(prompt_markers)'`, `scripts/with-slot.sh cargo nextest run --test build_rs_reads_its_own_tree --test packaged_includes` and `python3 -m pytest tests/test_build_git_dirty.py -q`
  Expected: all pass. `SERVER_INSTRUCTIONS` is unchanged (no markers exist yet).

- [ ] **Step 5: Commit** the four files — `refactor(prompts): build.rs, source.rs and the edit gate share the marker parser; section ends skip a next-section @seg line`.

### Task 3: Guides are stripped at run time; the marker-only diff check

**Files:**
- Modify: `src/prompts/mod.rs` — a `macro_rules! stripped` that takes an expression (a literal `include_str!` at the call site) and returns `&'static str` through a `static LazyLock<String>`; `topic_body`, `load_prompt`'s `RAW_WORKSPACE_ONBOARDING_PROMPT`, and every test that `include_str!`s an in-scope file (lines 2741, 2911, 3702, 5133, 5154, 5199, 5312, 5376, 5392, 5589) go through it; `SUBAGENT_OPENING_BODY` and `REMINDER_OPENING_BODY` become `pub static …: LazyLock<String>`.
- Modify: `src/tools/core/guide_emit.rs:149,166` (`.as_str()` on the statics), `src/server.rs:3348` (wrap with `stripped!`).
- Create: `scripts/marker-only-diff.py`, `tests/test_marker_only_diff.py`.
- Modify: `src/prompts/mod.rs` tests — `segmented()` and two tests (below).

**Interfaces:**
- Consumes: Task 1's `strip_segment_markers`, `segments`.
- Produces:
  - `macro_rules! stripped` — `stripped!(include_str!("guides/x.md")) -> &'static str`. Call sites keep the literal `include_str!`, which `src/librarian/code_refs.rs` (`read_by_a_program`) and `tests/packaged_includes.rs` read.
  - `#[cfg(test)] fn segmented() -> Vec<(&'static str, &'static str)>` in `src/prompts/mod.rs` tests — `(label, raw text)` of each segmented file or surface slice; empty after this task; each content task appends. A function, not a const: a surface slice comes from `extract_surface`, which is not `const`.
  - `scripts/marker-only-diff.py <path>...` — exit 0 when `git diff -U0 HEAD -- <path>` has no `-` line and every `+` line is a `@seg` marker (`is_marker_line` rule re-stated in Python, `@seg` only); exit 1 listing each offending line; exit 2 on a path git does not track.

- [ ] **Step 1: Write the failing tests**
  - `tests/test_marker_only_diff.py` (a temp git repo, as `tests/test_build_git_dirty.py` builds one): `test_added_markers_only_passes`, `test_a_changed_word_fails` (exit 1, names the line), `test_a_removed_line_fails`, `test_a_non_seg_comment_fails` (`<!-- @surface x -->` added → exit 1).
  - In `src/prompts/mod.rs` tests: `no_shipped_guide_text_holds_a_seg_marker` — for each topic of `GUIDE_TOPICS` via `topic_body`, `SUBAGENT_OPENING_BODY`, `REMINDER_OPENING_BODY`, `SERVER_INSTRUCTIONS`, the onboarding prompts: `!text.contains("<!-- @seg ")`. `every_segmented_text_is_covered` — for each `(label, raw)` in `segmented()`, `segments(raw)` is `Ok`.

- [ ] **Step 2: Run them to see them fail**

  Run: `python3 -m pytest tests/test_marker_only_diff.py -q`
  Expected: FAIL, script missing. (The two Rust tests pass vacuously until Task 5; Review Focus 5 gets its teeth there.)

- [ ] **Step 3: Implement** the macro, the statics and their callers, the wrapped reads and the script.

- [ ] **Step 4: Run**

  Run: `python3 -m pytest tests/test_marker_only_diff.py -q` and `scripts/with-slot.sh cargo nextest run --lib prompts::` and `scripts/with-slot.sh cargo nextest run --lib guide_emit`
  Expected: all pass.

- [ ] **Step 5: Commit** — `refactor(prompts): guides are stripped of @seg lines once at run time; marker-only diff check`.

### Task 4: The segment anchor form

**Files:**
- Modify: `src/librarian/lifecycle/anchor/mod.rs` — `AnchorTarget::Segment { path: String, name: String }`; `path()`; `Display` → `path#@name`; `parse_target`: a `.md` path whose fragment starts with `@` is a segment, and a name that fails `is_segment_name` is `BadForm`; `Source::cut` → `prompt_markers::segment_text`; `AnchorError::SegmentNotFound { name }` and `SegmentAmbiguous { name, lines }` with `Display` in the style of the heading variants; doc comments at `:51`, `:119` name the form.
- Modify: any non-exhaustive match the compiler names (`src/librarian/lifecycle/timeline/load.rs`, `src/cli/anchor_gate.rs`).
- Modify: help text naming the forms: `src/cli/anchors.rs:30`, `src/librarian/lifecycle/anchor/prepare.rs:14,86`, and the `--anchor` help of `box add` / `reaffirm` if it lists them.
- Test: `src/librarian/lifecycle/anchor/mod.rs` `mod tests`.

**Interfaces:**
- Consumes: Task 1's `segment_text`, `SegmentLookup`, `is_segment_name`.
- Produces: the anchor item `path.md#@<name> sha256:<hex>`, accepted by `codescout anchors --anchor`, `codescout box <key> add --anchor` and `reaffirm --anchor`.

- [ ] **Step 1: Write the failing tests**
  - Extend `target_forms_pick_the_variant_and_display_gives_the_form_back` (line ~562): `"a.md#@iron-law-1"` → `Segment { path: "a.md", name: "iron-law-1" }`, displays back the same; `"a.md#@"` and `"a.md#@Bad"` → `BadForm`; `"a.md#Heading"` stays `Heading`.
  - `segment_cut_returns_the_segment_text`: file `"<!-- @seg a -->\nA\n<!-- @seg b -->\nB\n"`, `cut(Segment{name:"b"})` → `"B\n"` (normalised as `target_text` does for headings); `"c"` → `SegmentNotFound`.
  - `a_segment_anchor_drifts_only_when_its_segment_changes`: hash of segment `a` is equal before and after `B` changes to `B2`, and differs after `A` changes to `A2`.

- [ ] **Step 2: Run them to see them fail**

  Run: `scripts/with-slot.sh cargo nextest run --lib anchor::`
  Expected: FAIL (no `Segment` variant).

- [ ] **Step 3: Implement** the changes above.

- [ ] **Step 4: Run**

  Run: `scripts/with-slot.sh cargo nextest run --lib -E 'test(anchor) | test(timeline)'`
  Expected: all pass. Then on a scratch copy, not the repo: `codescout anchors` of a scratch spec with `--anchor <committed .md with a @seg>#@<name>` prints `fresh`.

- [ ] **Step 5: Commit** — `feat(anchors): the segment form path.md#@<segment>`.

### Tasks 5–7: Segment the files

Each of the three tasks has the same steps; only the file list differs.

- **Task 5:** `src/prompts/source.md` (both surfaces: the first `@seg` line goes directly after each `<!-- @surface … -->` line), `guides/project-activation-bootstrap.md`, `-subagent.md`, `-reminder.md`, `guides/iron-laws-detail.md`. (Project 2's seed; `source.md` must name the quickref rows and each Iron Law as its own segment, e.g. `iron-law-full-read`, `quickref-know-name`.)
- **Task 6:** `guides/librarian.md`, `guides/librarian-runtime.md`, `guides/tracker-conventions.md`, `guides/scribe.md`, `guides/scripting.md`.
- **Task 7:** `guides/progressive-disclosure.md`, `guides/symbol-navigation.md`, `guides/workspace-state.md`, `src/prompts/workspace_onboarding_prompt.md`.

**Size rule (from the spec):** one segment is one rule, one list item copied or dropped as a unit, or one block that only makes sense whole (a table, a code example with its lead-in). A heading line belongs to the segment that follows it, so a `@seg` line that opens a section sits directly above the heading. Names say what the segment holds, not where it is.

- [ ] **Step 1:** Add `@seg` lines to the task's files. Change no other byte.
- [ ] **Step 2:** Append each file (for `source.md`: each surface slice, via `extract_surface(SOURCE, …)`) to `segmented()` in `src/prompts/mod.rs` tests.
- [ ] **Step 3: Verify**

  Run: `python3 scripts/marker-only-diff.py <the task's prompt files>` → exit 0.
  Run: `scripts/with-slot.sh cargo nextest run --lib prompts::` → `every_segmented_text_is_covered` and `no_shipped_guide_text_holds_a_seg_marker` pass, with the new files in them.
- [ ] **Step 4: Commit** the prompt files and `src/prompts/mod.rs` — `refactor(prompts): segment <files>`.
- [ ] **Step 5: Re-anchor what the commit made stale.** For each prompt file of the task, find the documents anchored at it (`git grep -n "^- <path>[ #]" -- '*.md'` over frontmatter). For a live box entry: run `codescout box <box> check` first; when the marker file is its only changed anchor, `codescout box <box> reaffirm <entry> --text "re-hashed: @seg markers added, text unchanged" -`; when another anchor of it changed too, leave it and name it in the task report. Skip terminal entries. For a spec or plan: `codescout anchors <doc> --reaffirm` under the same rule. Commit the printed paths by name — `docs: re-anchor after segmenting <files>`.

### Task 8: Close the scope and document the segment

**Files:**
- Modify: `src/prompts/mod.rs` tests — `segmented_covers_the_whole_scope`: the labels in `segmented()` equal the scope list (both `source.md` surfaces, the `*.md` files of `src/prompts/guides/` listed at run time, `workspace_onboarding_prompt.md`).
- Modify: `src/prompts/README.md` — a section `## Segments`: what a segment is, the marker and name rule, full coverage, the size rule, that `build.rs` and `stripped!` remove the lines, the anchor form `path.md#@<segment>`, and that a marker example in a prompt is quoted inline, with other text on its line (Review Focus 2). Present tense only.
- Modify: `docs/boxes/context-engineering/context-map/readme.md` § Anchors and `.codescout/box/templates/context-map/readme.md` — add `--anchor path.md#@segment` to the anchor forms.

- [ ] **Step 1:** Write `segmented_covers_the_whole_scope`; run `scripts/with-slot.sh cargo nextest run --lib segmented_covers` → passes (fails if Tasks 5–7 left a file out).
- [ ] **Step 2:** Write the README section and the two readme lines.
- [ ] **Step 3:** Run `./scripts/gate.sh` → green. Report any red lane with its names; do not mark the plan done on red.
- [ ] **Step 4: Commit** — `docs(prompts): the segment rule; the context map names the segment anchor`.

## Outcome

What the code differs in from the plan above:

- **Task 1:** 7 inline `extract_*` tests moved from `src/prompts/source.rs` to `prompt_markers.rs`, not 10.
- **`segments()`** also refuses a mid-text `@end` or `@surface` line (`Uncovered` at that line): such a line closes a segment and leaves the lines after it in none.
- **`is_seg_marker_line`** is one function in `prompt_markers.rs`; `strip_segment_markers`, the `edit_file` section reader and the tests all call it.
- **Section edits:** `insert_before` and `remove`, as well as the section end, treat a run of `@seg` lines directly before a heading as the start of that heading's section (`seg_run_start` in `section_edit.rs`). Heading anchors do not: `heading_text` still hashes the next section's `@seg` line, as the spec rules.
- **`segmented()`** is a function, not a const, because a surface slice comes from `extract_surface`. `segmented_covers_the_whole_scope` reads `src/prompts/guides/` at run time, so a guide added without segments fails it.
- **`scripts/marker-only-diff.py`** is hardened beyond the plan: it ignores colour config, external diff and textconv drivers, passes binary files as a failure, and splits the diff on `\n` only.
- **Anchor gate:** `src/cli/anchor_gate.rs` maps `SegmentNotFound` to "the segment is removed or renamed", as for a heading.
- **Tasks 5-7** ran from one brief for the three tasks, and each re-anchored the box entries and documents of its files in a separate commit.
- **Marker examples:** the parser matches a line by its trimmed text, so a marker alone on its line is a marker whatever its indent or fence. The README tells authors to quote an example inline with other text on its line, not to indent it by four spaces (Review Focus 2 and Task 8 above).
- **Task 8, readmes:** `docs/boxes/context-engineering/context-map/readme.md` holds no `## Anchors` section; the box shows the one in `.codescout/box/templates/context-map/readme.md`, which gained `--anchor path.md#@segment`.
- **Anchors of this plan** point at the live parser symbols (`prompt_markers.rs#extract_surface`, `#is_marker_line`) in place of the removed copies.
