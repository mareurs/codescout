---
anchors:
- build.rs#emit_prompt_surfaces sha256:8088f26e01e13a47e94888c07659bc86a85f41561485ad3c9db23de9d83edaed
- src/markdown/prompt_markers.rs#strip_segment_markers sha256:7d5ba124b687c2ebe049ee2af2ecea8ffcc6aa96f6348723a37ea37f32e414d5
- tests/packaged_includes.rs#is_build_generated sha256:352e7a502074e9e278b1501c0910a897032a2d4e3741179e6d0cb3a8243b739a
- src/librarian/code_refs.rs#read_by_a_program sha256:67c473cb10dc5c9131269b9363fed7c157cf8c21b5bd19fc7cee04666d7c8a01
- .codescout/box/templates/context-composition/scripts/compose.py#_read sha256:021539e24ab8d398872eb80855a97c57485400f70dedd2a478d9c9fd748b9ede
- src/server.rs#static_doc_sources sha256:fa309f89c6de5e23903b1d1eb742ebf088df7ea32dfc5595a97755c18ad812ea
- src/librarian/tools/audit_doc_refs/mod.rs#DEFAULT_AUDIT_EXCLUDES sha256:393a70d65782cf79ef8968ab5c182b851bd1bc6cea0246b32c08f8060b8ac2a1
---

# Prompt text in the box: every segment's text moves into `context-engineering/composition`, one segment at a time

Date: 2026-12-13. Status: draft, for the operator's approval. Step "A" of
[[2026-12-13-prompt-engineering-graph-design]] (which decided "B now, A later"); it rests on project 1,
[[2026-12-13-prompt-surface-segments-design]] (the `@seg` markers and their one parser).

## Intent

The operator wants every prompt of codescout held in the box `context-engineering`, as the graph spec's
intent already said ("every prompt of the project held in a box"). Today the box describes the prompts and
points at them with anchors; the text lives in `src/prompts/`. After this step the text of a segment lives
in the box, and the build assembles the prompts from it. The anchor turns around: the code reads the
fragment.

The aim is one place for prompt text. A new prompt can then be composed from pieces that already ship,
and a rule has one text that every surface using it takes.

**Measured 2026-12-13, before this design:** over the 259 segments of the 14 segmented files, no segment
body occurs twice, no line of 50 or more characters occurs in two files, and one sentence ("codescout box
lists the boxes") occurs in two files. The rules that repeat are paraphrases (the one-line "ALWAYS
VERIFY" of the subagent guide and the long one of the main guide; Iron Law 1 and its restatement in
`symbol-navigation.md`). So "move only the shared pieces" has nothing to move, and it would keep text in
two places for good. This design moves everything, in steps, and ends with one place.

## Decided by the operator (2026-12-13)

- **All text moves into the box, one step at a time** ("variant 2 as the road to variant 1"). During the
  move, text lives in two places; the move ends when no prompt source file holds text outside its
  markers.
- **A check that what is in the box is no longer in the source** ("si verificare ca ce e in box nu se mai
  gaseste in sources.md"). It runs in the gate.
- **The collection is `context-engineering/composition`**, made from the template `context-composition`
  (moved and renamed the same day: 751805b5c, ece10d4d6).
- **Tool descriptions stay out of the project** (operator, S1, earlier in the same session). This design
  does not touch them.

## Goals

- A **migrated segment** keeps its marker line `<!-- @seg <name> -->` in its source file, and its body
  becomes exactly one line: `<!-- @box -->`.
- Its text is the file `docs/boxes/context-engineering/composition/files/<entry-key>/<name>.md`, attached
  to the segment's `fragment` entry with `codescout box context-engineering/composition edit <entry>
  --attach <file>`. The file holds exactly the bytes the segment body held, so the assembled prompt is
  byte-identical.
- **The move covers the 11 delivered files**: `source.md`, `workspace_onboarding_prompt.md` and the nine
  guides an agent can receive. `iron-laws-detail.md`, `librarian-runtime.md` and `scripting.md` are read
  only by tests and `get_guide` refuses them (`src/tools/guide.rs`, `previously_pull_only`); no surface
  entry anchors them. They stay out of the move and keep their text (session's call, after the builder
  check).
- **`build.rs` assembles every segmented file**: `src/prompts/source.md` (as today, per surface),
  `src/prompts/workspace_onboarding_prompt.md` and every `src/prompts/guides/*.md`. For each `@box`
  segment it puts in the text file found by the segment name, then strips the `@seg` marker lines as
  today, and writes the result into `OUT_DIR`. The code reads the assembled files only.
- **A migration step is byte-neutral.** Every assembled prompt after the step equals the prompt before
  it, byte for byte. A step changes where text lives, never what an agent reads.
- **The gate checks:**
  1. no text of a box text file remains in a prompt source file (the operator's check);
  2. every `@box` segment finds exactly one text file, and every text file is used by exactly one `@box`
     segment;
  3. segment names are unique over all 14 files (the lookup is by name);
  4. the text files are in the published package.
- **`compose` reads a migrated fragment's text from its text file**, and cuts an unmigrated one from its
  anchor as today.

## Non-goals

- Changing any prompt text. Joining two paraphrases into one text is a prompt change; it goes through the
  subtract-and-measure protocol of `src/prompts/README.md`, not through this design.
- Reading the box at run time. The binary ships on crates.io; on a user's machine there is no box.
- `.codescout/system-prompt.md`. It is a file of the user's project, read at run time from that project,
  and it has no segments.
- Prompt text held in Rust string constants (`src/prompts/builders.rs` and others). It has no segments.
- Removing the source files at the end. When every segment is `@box`, the files still give the order of
  the segments and the surfaces; whether that order moves into the box is a later decision.
- The external consumer repository.

## Anti-goals

- A step that changes an assembled byte. That would be an unmeasured prompt change.
- Text that a reader of `source.md` cannot find. From `<!-- @seg <name> -->` the text must be one lookup
  away (below).

## Constraints (read 2026-12-13)

- **The package excludes `docs/`** (`Cargo.toml` `exclude`), and re-includes single files with `!`
  (`!docs/PROGRESSIVE_DISCOVERABILITY.md`). `cargo package --list` shows that a `!` path under `docs/` is
  packaged. `cargo publish` builds from the package, so a text file that is not packaged breaks the
  publish build.
- **`build.rs` has no build dependencies** and compiles the one marker parser
  (`src/markdown/prompt_markers.rs`) by `#[path]`. The assembly stays std-only and uses that parser.
- **`tests/packaged_includes.rs`** checks that every `include_str!` path is packaged, and skips the
  `OUT_DIR` form (`is_build_generated`). Nothing checks the files `build.rs` reads; goal 4 adds that.
- **`read_by_a_program`** (`src/librarian/code_refs.rs`) counts a markdown file as read by a program when
  an `include_str!` names it. After this step the guides are named only through `OUT_DIR`, and the text
  files by no `include_str!`. Both must still count as read by a program.
- **`include_str!` literals of the guides appear in about 40 places** of `src/prompts/mod.rs`, most of them
  tests (`grep include_str! src/prompts/mod.rs`). They change to the assembled files, except the tests of
  the markers themselves (`tests/segmented`), which read the raw files on purpose.
- **26 anchors target a segment** (`path.md#@<name>`): the 25 fragments of the collection and one spec.
  About 19 anchors target a whole prompt file (the `context-map` surface entries). A migration step
  changes those files, so their entries need `reaffirm` in the same step.
- **`box edit --attach F`** copies a file into `files/<entry-key>/` of the box, committed with the entry
  when the printed commit line runs.
- **Segment names are unique over the 14 files today** (259 names, no duplicate), but a test enforces it
  only over `source.md`.
- **Only 25 of the 259 segments have a fragment entry**, in 4 files. A segment needs an entry before it can
  move.

## Approaches

1. **The text in a file attached to the fragment (picked).** Raw markdown, so a prompt's own headings
   and code fences do not meet the entry's body sections. `build.rs` finds a file by name with no parsing
   of entry markdown. Cost: two files per migrated fragment (the entry and its text).
2. **The text in the entry body** (a `**Text:**` section or a fenced block). One file per fragment, but
   prompt text holds `##` headings and code fences that collide with the body's sections and fences, and
   `build.rs` would have to parse entry markdown. Rejected.
3. **The box renders `source.md`** (a verb writes the files from the box; the build stays as it is).
   No build change, but the text stays in two places, against the operator's check. Rejected.

Picked by the session (the operator handed over the how, 2026-12-13: "ok, go").

## Design

### The marker

A migrated segment, in its source file:

```
<!-- @seg iron-law-run-command -->
<!-- @box -->
```

`@box` is a new marker of the shared parser. It is legal only as the whole body of a segment; anywhere
else the parser refuses the file, the way it refuses a stray `@end` today.

From the marker, the text is one lookup away, by the segment name:
`docs/boxes/context-engineering/composition/files/*/iron-law-run-command.md`, or
`codescout box context-engineering/composition show iron-law-run-command` (a fragment's title starts
with its segment name, and `show` resolves a fragment of the title).

### The text file

`files/<entry-key>/<segment name>.md`, holding the segment body as it was, byte for byte (its trailing
newline included). The fragment entry keeps its description (`**Holds:**`) and its relation lines. Its
anchor moves from the segment to its own text file (`files/<entry-key>/<name>.md`), so an edit of the
text still flags the fragment (`judged_kinds: fragment`) and its `**Holds:**` is re-read. The
collection's `check` verb, when it reports a drifted fragment, also names the surface entries the
fragment is `**Part of:**`, because the surface entries' anchors on the source files no longer change
when the text does (session's call, after the builder check).

**When a migrated fragment is superseded**, its text file moves to the new entry's folder (`git mv`) in
the same commit; a dropped fragment's segment is removed from its source file, and its text file with
it. Check 2 fails on a leftover. The readme says both in one line.

### Assembly

`build.rs`, for each segmented file:

1. Parse it with the shared parser.
2. For each `@box` segment, read `docs/boxes/context-engineering/composition/files/*/<name>.md`; zero or
   two matches stop the build with a message naming the segment and what was found.
3. Put the text in place of the `@box` line, strip the `@seg` lines (as `strip_segment_markers` does
   today), and write `OUT_DIR/<the file's path under src/prompts/>`.
4. Emit `cargo:rerun-if-changed` for every source file and for the `files/` folder of the collection.

`source.md` keeps its per-surface slicing (`SURFACES`, `extract_surface`); assembly happens before the
slice. `mod.rs` reads every guide and the onboarding prompt from `OUT_DIR`; the `stripped!` macro is no
longer needed for them.

### The checks (gate)

A Rust test module beside the other prompt tests, reading the checkout:

1. **No box text in the source.** For every text file, every line with 20 or more non-space characters,
   trimmed, that is neither a heading (`#`) nor an HTML comment line (`<!-- … -->`), does not occur as a
   trimmed line in any of the 14 source files. The test names the text file, the line and the source
   file and line where it found it. Headings and comment lines are left out because they repeat
   legitimately: `## Path-relative annotation` is in two guides, and `<!-- serves: … -->` lines repeat
   inside one guide (measured by the builder check).
2. **One text per `@box`, one `@box` per text.** A text file is any `*.md` under the collection's
   `files/*/`. Every `@box` segment finds exactly one; every text file's name is a `@box` segment of some
   source file.
3. **Unique segment names** over all 14 files.
4. **Packaged.** Every text file and every source file that `build.rs` reads is in the package: the test
   reads the `exclude` list of `Cargo.toml` and matches it the way `tests/packaged_includes.rs` matches
   include paths, or the builder finds a cheaper exact check.

### The steps

- **Step 0, the mechanism, with no segment moved.** The `@box` marker, the assembly in `build.rs`, the
  `OUT_DIR` reads in `mod.rs` and in `src/server.rs` (the `doc://` page), the four checks, the `exclude`
  entry, `read_by_a_program`, the two scanners, `compose` reading text files, the `check` verb (a drifted
  fragment names its surfaces; no finding for a missing `**Provides:**`), the collection readme lines,
  and `src/prompts/README.md` (where prompt text lives and how to edit it). Every shipped surface is
  byte-identical to today's.
- **Step 1, the 25 fragments that exist.** Attach each text, put `@box` in its segment, move its anchor
  to its text file, `reaffirm` the `context-map` entries of the changed files. Byte-neutral.
- **Steps 2..n, one source file per step.** File a fragment entry for each segment that has none (its
  title starts with the segment name; `**Part of:**` its surface entry; `**Provides:**` when a feature
  fits), then move the file's segments as in step 1.
- **Done** when every segment of the 11 delivered files is `@box`.

The first implementation plan covers steps 0 and 1. Each later step gets its own short plan, because
each files new fragment entries whose `**Holds:**` lines are written by reading the segment (session's
call, after the builder check). Then check 1 also holds in the strong form: a
  source file holds marker lines only.

### Byte-neutral, verified

Byte-neutral covers every shipped surface, not only the files in `OUT_DIR`: the guides an agent gets,
the two `source.md` surfaces (already pinned by `tests/fixtures/prompt_surfaces/`), the onboarding
prompt, and the `doc://` page that `src/server.rs` (`static_doc_sources`) serves from `librarian.md`
through `stripped!(include_str!(…))`. That page must read the assembled file too, or it would ship a
bare `<!-- @box -->` line while the `OUT_DIR` hashes still match.

Before and after each step, hash every shipped surface (a test or a script that prints the hashes). The
step is done only when the two lists are equal. This is a check of the step, not a permanent mechanism,
because the assembled bytes change legitimately when a prompt is edited.

### Scanners that read prompt text

A scanner that reads the raw prompt files reads the assembled text after this step, or it checks marker
lines only. A scanner that excludes the prompt files also excludes the text files: `audit_doc_refs`
(`DEFAULT_AUDIT_EXCLUDES` lists the prompt payloads because their example paths are placeholders) gains
`docs/boxes/context-engineering/composition/files/**`.

`tests/doc_tool_refs.rs` (dead tool calls in the guides) reads the text files too. Step 1 found that it
could not at first: the line `workspace(activate, foreign)` in `quickref-activate-home` failed its
parameter scan, and fixing the line changes shipped prompt bytes, which a byte-neutral step must not do.
A later change wrote the line as `workspace(activate, <foreign>)` (a value placeholder, which the scan
allows) and the scan now walks the text folder. The residual
`2026-12-13-doc-tool-refs-does-not-scan-the-prompt-text-files-in-the-box` is closed.

The Python probe `scripts/probe_guide_section_use.py` measures the sections of each guide. It reads a
guide through `read_guide`, which puts the text file in place of each `<!-- @box -->` line, as the build
does. A reader of the raw guide sees no headings once a guide has moved.

### Fragments of steps 2..n, and `**Provides:**`

Most segments give no feature on their own (a heading, a lead sentence). A fragment filed in steps 2..n
has `**Part of:**` and, when one fits, `**Provides:**`. The collection's `check` verb stops reporting a
fragment without `**Provides:**` (template and collection copy together) (session's call, after the
builder check).

### How an agent edits a prompt after this

To change a migrated segment, edit its text file (an ordinary markdown file; `edit_file` works). The
prompt edit rules of `src/prompts/README.md` apply to the text file as they applied to the segment. To
add a segment, add `<!-- @seg <name> -->` and `<!-- @box -->` to the source file, file the fragment, and
attach the text.

## IRON LAW costs

- **Simplicity:** a new marker (`@box`) and a second place for text during the move. Worth it because the
  move ends with one place, and each step is byte-neutral, so it can stop at any step without harm.
- **Natural for an agent:** an agent that opens `source.md` sees `@box` where text was. The lookup is by
  the segment name it already sees, and the README says it in one line.

## Left to the builder

- The exact form of the packaged check (goal 4).
- How `read_by_a_program` learns about the files `build.rs` reads: a rule for the collection's `files/`
  folder and for `src/prompts/**/*.md`, or a list that `build.rs` and the rule share.
- The name and place of the test module, and of the helper that prints the assembled hashes.
- Whether the `stripped!` macro goes away entirely or stays for files outside the 14.

## Revisit when

- A step cannot stay byte-neutral (a text file would need different bytes than the segment): stop and
  ask; it is a prompt change.
- Every segment is `@box`: decide whether the order of the segments moves into the box too.
- The external consumer wants its prompts in its own box the same way: the template carries the `compose` change,
  the build side is per repository.
