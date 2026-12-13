> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 2 section after the line of dashes.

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

