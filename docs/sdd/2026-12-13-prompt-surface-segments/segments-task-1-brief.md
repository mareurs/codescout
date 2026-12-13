> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 1 section after the line of dashes.

---
anchors:
- build.rs#emit_prompt_surfaces sha256:86adac8f5df6e3b8a32e39343ba14b4d6a67f4db9e0350508b75de47642a5363
- src/prompts/source.rs#extract_surface sha256:1ed636425ef4b2b050e36a88de7394503a99d8968e3f2773c8230babdfeac41e
- src/markdown/section_edit.rs#compute_section_end sha256:97dd6d3173b649909ae40345e36b977c825cfbd695bc80b1b3f10b06ee8f6861
- src/markdown/section_edit.rs#extract_surface_markers sha256:ac6f6f4b4b1ce96ee2d20816b9a86731188aaa6484f8ba302bfb5c960b1ae860
- src/librarian/lifecycle/anchor/mod.rs#parse_target sha256:a26218589a804199e395aeb8f1e1eb0557edd8765ca72c5f53601e48a6b8ff88
- src/prompts/mod.rs#topic_body sha256:31f5cea2ffa97795959b349f19f01ce6ff1e0d6e4bf7ea2c030b58cffc758edb
- tests/build_rs_reads_its_own_tree.rs#write_probe_crate sha256:ce31cea6ca7033459ad31a419b837191fced3d26fe6d1fc01cd028a215a2c826
---

# Prompt Surface Segments Implementation Plan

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
2. **A marker inside a fenced code block** (an example in a guide or the README) — it IS a marker, as `@surface` is; the README tells authors to indent an example by four spaces or quote it inline. Test in Task 1 pins the fence-blind rule.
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

