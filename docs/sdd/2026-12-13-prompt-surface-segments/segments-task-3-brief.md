> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 3 section after the line of dashes.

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

### Task 3: Guides are stripped at run time; the marker-only diff check

**Files:**
- Modify: `src/prompts/mod.rs` — a `macro_rules! stripped` that takes an expression (a literal `include_str!` at the call site) and returns `&'static str` through a `static LazyLock<String>`; `topic_body`, `load_prompt`'s `RAW_WORKSPACE_ONBOARDING_PROMPT`, and every test that `include_str!`s an in-scope file (lines 2741, 2911, 3702, 5133, 5154, 5199, 5312, 5376, 5392, 5589) go through it; `SUBAGENT_OPENING_BODY` and `REMINDER_OPENING_BODY` become `pub static …: LazyLock<String>`.
- Modify: `src/tools/core/guide_emit.rs:149,166` (`.as_str()` on the statics), `src/server.rs:3348` (wrap with `stripped!`).
- Create: `scripts/marker-only-diff.py`, `tests/test_marker_only_diff.py`.
- Modify: `src/prompts/mod.rs` tests — `SEGMENTED` and two tests (below).

**Interfaces:**
- Consumes: Task 1's `strip_segment_markers`, `segments`.
- Produces:
  - `macro_rules! stripped` — `stripped!(include_str!("guides/x.md")) -> &'static str`. Call sites keep the literal `include_str!`, which `src/librarian/code_refs.rs` (`read_by_a_program`) and `tests/packaged_includes.rs` read.
  - `#[cfg(test)] const SEGMENTED: &[(&str, &str)]` in `src/prompts/mod.rs` tests — `(label, raw text)` of each segmented file or surface slice; empty after this task; each content task appends.
  - `scripts/marker-only-diff.py <path>...` — exit 0 when `git diff -U0 HEAD -- <path>` has no `-` line and every `+` line is a `@seg` marker (`is_marker_line` rule re-stated in Python, `@seg` only); exit 1 listing each offending line; exit 2 on a path git does not track.

- [ ] **Step 1: Write the failing tests**
  - `tests/test_marker_only_diff.py` (a temp git repo, as `tests/test_build_git_dirty.py` builds one): `test_added_markers_only_passes`, `test_a_changed_word_fails` (exit 1, names the line), `test_a_removed_line_fails`, `test_a_non_seg_comment_fails` (`<!-- @surface x -->` added → exit 1).
  - In `src/prompts/mod.rs` tests: `no_shipped_guide_text_holds_a_seg_marker` — for each topic of `GUIDE_TOPICS` via `topic_body`, `SUBAGENT_OPENING_BODY`, `REMINDER_OPENING_BODY`, `SERVER_INSTRUCTIONS`, the onboarding prompts: `!text.contains("<!-- @seg ")`. `every_segmented_text_is_covered` — for each `(label, raw)` in `SEGMENTED`, `segments(raw)` is `Ok`.

- [ ] **Step 2: Run them to see them fail**

  Run: `python3 -m pytest tests/test_marker_only_diff.py -q`
  Expected: FAIL, script missing. (The two Rust tests pass vacuously until Task 5; Review Focus 5 gets its teeth there.)

- [ ] **Step 3: Implement** the macro, the statics and their callers, the wrapped reads and the script.

- [ ] **Step 4: Run**

  Run: `python3 -m pytest tests/test_marker_only_diff.py -q` and `scripts/with-slot.sh cargo nextest run --lib prompts::` and `scripts/with-slot.sh cargo nextest run --lib guide_emit`
  Expected: all pass.

- [ ] **Step 5: Commit** — `refactor(prompts): guides are stripped of @seg lines once at run time; marker-only diff check`.

