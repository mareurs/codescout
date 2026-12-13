---
anchors:
- build.rs#emit_prompt_surfaces sha256:6ec75baa39e9ef714b1d458767743717e5d74b7c74b998dddee2d7772f963854
- src/markdown/prompt_markers.rs#extract_surface sha256:2de2f4971413dc83db5c39be2ab5a2c46162ee681135d37f9afbae652cef673e
- src/markdown/prompt_markers.rs#is_marker_line sha256:6b8db8bc77746c854d505fc805ad33fb92f38c15f6f072408f6f53d5525924ea
- src/markdown/section_edit.rs#find_lost_surface_markers sha256:92d069cf66811f13eec10a5c10a06239e048d06d66d3a6d20eefb4908dee6356
- src/librarian/lifecycle/anchor/mod.rs#parse_target sha256:aec46e39786ca2dcd7f699d02fd746f1b16041f934bd242483246e759962324f
- src/librarian/lifecycle/anchor/mod.rs#impl Source/cut sha256:faff298225e754ddc6618d3a2a5ab1aef99d54182f64cd71590297003349fcbc
- src/prompts/mod.rs#topic_body sha256:02c92eeca32a3d98583e66d3c41e87dcf607ee7579a5a24c7516a40c6d3e9d67
---

# Prompt surfaces in named segments

Date: 2026-12-13. Status: draft, for the operator's approval. Project 1 of 2; project 2 is
[[2026-12-13-prompt-engineering-graph-design]], which anchors its fragments on these segments.

## Intent

The operator wants every prompt surface of codescout refactored into named segments, so that one
rule or one block of a prompt can be addressed by name: anchored by a box entry, found, and later
assembled. The immediate user is the prompt-engineering graph (project 2): a `fragment` entry must
anchor exactly one rule, and today an anchor reaches no finer than a markdown heading
(`parse_target`, `src/librarian/lifecycle/anchor/mod.rs:122`), while `## Iron Laws` in
`src/prompts/source.md` holds six rules under one heading.

The longer aim is step "A" of project 2: code that assembles prompts from segments by name. This
project must not block it.

## Decided by the operator (2026-12-13)

- **Form S1: markers inside the existing files**, not one file per segment. A prompt stays readable
  as one file.
- **Scope:** the two surfaces of `src/prompts/source.md` (`server_instructions`,
  `onboarding_prompt`), every guide in `src/prompts/guides/`, and
  `src/prompts/workspace_onboarding_prompt.md`. **Tool descriptions (`tools/list`) are out.**
  *Author's call, from the builder check:* "every guide" includes the three reference guides that
  are compiled into no shipped const (`iron-laws-detail.md`, `librarian-runtime.md`, `scripting.md`;
  only tests read them, and `get_guide` refuses them, `src/tools/guide.rs:222`). Project 2's seed
  anchors fragments in `iron-laws-detail.md`. For these three, "same bytes" means: the stripped
  text equals the file before markers, and the tests read the stripped text.

## Goals

- A segment marker, one family with the existing `@surface` marker:
  ```
  <!-- @seg iron-law-full-read -->
  1. NEVER full-read source → symbols(path) overview, …
  <!-- @seg iron-law-edit-code -->
  2. NEVER text-edit structural code → edit_code (LSP-aware).
  ```
  A segment runs from its marker line to the next `@seg` marker, the `@end` of its surface, or the
  end of the file. The marker line is alone on its line (the line-anchored rule of
  `extract_surface`, `src/prompts/source.rs:46`).
- **Every byte of a surface lies in exactly one segment** (full coverage), so a surface is the
  concatenation of its segments. This is what makes step "A" possible later.
- **The agent receives the same bytes as today.** Markers are removed before the text is compiled in.
  For every surface in scope, the shipped text after this change equals the shipped text before it,
  byte for byte.
- **A new anchor form, `path.md#@<segment>`**, which cuts the segment's text (without its marker
  line) and hashes it, like a heading anchor cuts a section. It serves every box (`context-map`
  included), not only project 2.
- **One parser of prompt markers in the crate** (`@surface`, `@end`, `@seg`), used by the prompt
  slicer and by the `edit_file` marker gate (`extract_surface_markers`,
  `src/markdown/section_edit.rs:29`, today a third parser). The build script keeps its one
  permitted copy, and a test feeds both the same inputs and requires the same output.

## Non-goals

- Assembling a surface from segments at run time (step "A").
- Tool descriptions; `.codescout/system-prompt.md` (a user file read from disk, not compiled in);
  `memory-templates.md`; `shape_census.txt`.
- Changing what any prompt says. Moving a line, rewording or fixing text is out of scope: the
  byte-equality check forbids it.
- A segment registry, an index file or any list of segments outside the files themselves.

## Anti-goals

- A second marker system next to `@surface`. `@seg` uses the same comment shape, the same line rule
  and the same parser module.
- Markers in shipped bytes. A marker that reaches an agent costs tokens on every session and is noise.
- A refactor whose equality check could pass on changed text (see Verification).

## Constraints (verified 2026-12-13)

- `build.rs` slices `source.md` into `OUT_DIR` (`emit_prompt_surfaces`, `build.rs:140`) and holds a
  copy of `extract_surface` (`build.rs:179`), because a build script cannot `use` crate code.
  **The two copies already disagree** (builder check, verified): `build.rs` finds markers by
  substring (`source.find(&open)`, `rest.find("<!-- @end -->")`), while `src/prompts/source.rs:46`
  matches a marker only alone on its line (the F-5 fix). This project makes `build.rs` line-anchored
  too. That is a behaviour change of the build script; the byte-equality check shows it changes no
  shipped byte today.
- Guides are compiled in directly with `include_str!("guides/<topic>.md")`: `topic_body`
  (`src/prompts/mod.rs:757-770`), the consts `SUBAGENT_OPENING_BODY` and `REMINDER_OPENING_BODY`
  (`:744-753`, read by `src/tools/core/guide_emit.rs:149, 166`), `workspace_onboarding_prompt.md`
  (`:1000`) and `guides/librarian.md` in `src/server.rs:3348`. They must go through the build script
  (or an equivalent const-time strip) so their markers are removed.
- Tests read guides with `include_str!` directly at about ten sites (`src/prompts/mod.rs:2741, 2911,
  3702, 5133, 5154, 5199, 5312, 5376, 5392, 5589`); each must read the stripped text.
- **Existing anchors on in-scope files** (verified: 18 whole-file or heading anchors, in
  `context-engineering/context-map`, `quality/bugs`, `runtime/residuals` and three specs) change hash when a
  file gains markers. The anchor gate never compares hashes (`src/cli/anchor_gate.rs:14`), so nothing
  blocks, but their drift reports would turn stale.
- The anchor cut dispatches on the target kind in one place: `Source::cut`
  (`src/librarian/lifecycle/anchor/mod.rs:242`), with `parse_target` (`:122`) and `Display` (`:55`).
  Today `path.md#@x` parses as a heading named `@x`; the new form takes precedence when the
  fragment starts with `@`.
- `src/prompts/withhold.rs` cuts shipped prose into units (`units_of`); it runs on the stripped text,
  so markers do not change it.

## Approaches

- **S1, markers in place** — chosen by the operator. Cost: Rust changes in `build.rs`, the guide
  includes and the anchor subsystem.
- **S2, one file per segment and a list per surface** — rejected: hundreds of small files, and no
  file holds a whole prompt, so an agent editing a prompt cannot guess which file to open. Its one
  advantage (whole-file anchors work today) is bought back by the new anchor form.
- **(c) A heading per rule** — rejected: changes shipped bytes, the slice cap and snapshot fixtures.

## Design

### Segment names

- Lowercase words joined by `-`, unique within one file. A name says what the segment holds
  (`iron-law-full-read`, `quickref-know-name`), not where it is (`section-2`).
- Size: one rule, one list item that is copied or dropped as a unit, or one block that only makes
  sense whole (a table, a code example with its lead-in). A heading line belongs to the segment that
  follows it.

### Verification of byte equality

Before the first marker is added, record the shipped text of every surface in scope (the
`OUT_DIR` slices and every `topic_body` / const body) as a fixture of SHA-256 hashes. After the
change, a test computes the same hashes from the compiled consts and compares. The fixture is
removed or turned into a regular snapshot at the end. A test proves it can fail: one marker left
unstripped makes it red.

### Markers and section edits

*Author's call, from the builder check.* A `@seg` marker that opens a segment starting with a heading
sits on the line just before that heading. The markdown section reader therefore counts a run of
marker lines directly before a heading as the start of the next section, not the end of the
previous one. A heading `replace` of section N then neither drops nor needs the marker of section
N+1. The `edit_file` marker gate extends to `@seg`: a `replace` whose new body drops a marker that
lay inside the old body is refused unless `force=true`, as `@surface` and `@end` are today.

### Existing anchors

*Author's call.* The commit that adds markers to a file also re-anchors every entry and document
anchored at that file (`codescout box <box> reaffirm`, or `codescout anchors` for a spec). The text
they describe has not changed, so the re-anchor is true. The hash rule of File and Heading cuts
stays as it is: making every cut skip `@seg` lines would change hashing for every box of every
project.

### Checks

- A surface in scope with a byte outside any segment, a duplicate name in a file, or a malformed
  marker fails a test that runs in the gate.
- The anchor tests gain the segment form: parse, display, cut, and drift when the segment's text
  changes but the rest of the file does not.

### Prompt editing guide

`src/prompts/README.md` gains a short section: what a segment is, the name rule, that every byte is
in one, and that the marker is stripped. The "prompt surface moves with the behaviour" rule applies.

## Left to the builder

- Whether guides go through `build.rs` into `OUT_DIR` or are stripped by a `const fn`; whichever
  keeps one parser and works with the build-script reuse across checkouts noted in
  `emit_prompt_surfaces`.
- The segment boundaries and names of each file, within the size rule.
- The order of files (`source.md` first is suggested: project 2's seed uses it).

## Revisit when

- Step "A" starts: segments become the units the code assembles; a list of segments per surface
  may appear then, not before.
- The tool descriptions need fragments: they are Rust strings and need their own design.
