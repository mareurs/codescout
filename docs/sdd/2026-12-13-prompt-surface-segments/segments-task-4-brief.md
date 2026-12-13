> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 4 section after the line of dashes.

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
- [ ] **Step 2:** Append each file (for `source.md`: each surface slice, via `extract_surface(SOURCE, …)`) to `SEGMENTED` in `src/prompts/mod.rs` tests.
- [ ] **Step 3: Verify**

  Run: `python3 scripts/marker-only-diff.py <the task's prompt files>` → exit 0.
  Run: `scripts/with-slot.sh cargo nextest run --lib prompts::` → `every_segmented_text_is_covered` and `no_shipped_guide_text_holds_a_seg_marker` pass, with the new files in them.
- [ ] **Step 4: Commit** the prompt files and `src/prompts/mod.rs` — `refactor(prompts): segment <files>`.
- [ ] **Step 5: Re-anchor what the commit made stale.** For each prompt file of the task, find the documents anchored at it (`git grep -n "^- <path>[ #]" -- '*.md'` over frontmatter). For a live box entry: run `codescout box <box> check` first; when the marker file is its only changed anchor, `codescout box <box> reaffirm <entry> --text "re-hashed: @seg markers added, text unchanged" -`; when another anchor of it changed too, leave it and name it in the task report. Skip terminal entries. For a spec or plan: `codescout anchors <doc> --reaffirm` under the same rule. Commit the printed paths by name — `docs: re-anchor after segmenting <files>`.

