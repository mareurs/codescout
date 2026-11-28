---
id: '391cc4ffa4abbb8b'
kind: bug
status: fixed
title: 'Two section parsers disagree on fences: the memory section verbs and the `sections=` filter read different section extents from one document'
owners:
- marius
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
closed: 2026-11-20
opened: 2026-11-19
severity: low
unverified: 'Not established after the fix: whether real topics hold an unclosed fence before a section (it is the unusual case); the `sections=` filter was tested on the pure function `filter_sections`, not through `memory(action="read", sections=...)`. The heavy Python suites, server-stack and the local ONNX path are outside the local gate (CI covers them).'
---

# BUG: two section parsers disagree on fenced headings: the memory section verbs and the `sections=` filter read different section extents from one document

## Summary

The memory section verbs (`src/memory/intent/text.rs`) and the code they hand the edit to (`src/tools/markdown/edit_markdown.rs`) decide whether a line is inside a code fence with different scopes: the first checks fence balance over the whole document, the second only from the section's heading onward. With an unclosed fence before the section, the span `drop` reports as removed (`old_section`) is shorter than the span the engine removes. A third parser, the `sections=` filter in `src/memory/filter.rs`, does not skip fenced lines at all, so a fenced `## comment` line in a topic whose sections are `###` changes which level it splits on, while `text.rs` ignores that line.

## Class fit

A section's extent is computed correctly inside one frame, the whole document for `locate` and `parse_all_headings`, the text from the section onward for `compute_section_end`, and the answer a caller reads (`old_section`, the anchors pruned from it) is published as if it described the span the engine acted on. Each parser confirms itself on its own input, which is why no test of either shows it. That is the trait of this class: a value right in one frame and published under a name that states another. It differs from the class's other members in that the frames are two fence-scan scopes of one markdown document, not a unit or a coordinate space.

## Symptom (Effect)

Measured 2026-11-19 (probe below).

1. `drop_section` over a document with an unclosed backtick fence before the section `S`, and a balanced `~~~` fence inside `S` that holds a `## fake` line:

```
doc         = "# T\n\n## A\n\n```\n\n## S\n\nbody\n\n~~~\n## fake\n~~~\n\n## Next\n\nn\n"
old_section = "## S\n\nbody\n\n~~~\n"
content     = "# T\n\n## A\n\n```\n\n## Next\n\nn\n"
```

`old_section` ends at the `## fake` line (the whole-document scan sees no fences, so `## fake` is a heading); the engine, scanning from `S` onward, sees the `~~~` block as balanced, masks `## fake`, and removes `S` through the closing `~~~` and the blank line. The removed text and `old_section` differ by `## fake\n~~~\n\n`.

2. A `###`-sectioned topic with a fenced `## comment` line: `topic_level` of `text.rs` answers 3, and `filter_sections(doc, &["A"])` of `filter.rs` answers `matched=false`, `available=["comment"]` for

```
"# T\n\n### A\n\nbody a\n\n```\n## comment\n```\n\n### B\n\nb\n"
```

so a topic whose sections the verbs address as `A` and `B` has the single section `comment` for `read` with `sections=`.

## Reproduction

Measured 2026-11-19 on the branch `feat/memory-intent-core-20261119` at `502a45131`, with a scratch test appended to `src/memory/intent/text.rs` (not committed; removed after the run, `git status` clean afterwards):

```
TMPDIR=/var/tmp/sdd-bugs scripts/with-slot.sh cargo nextest run --workspace --no-default-features --no-capture -E 'test(probe_items_1_2_3)'
```

It called `drop_section`, `topic_level` and `filter_sections` on the two documents above and printed the results quoted.

## Environment

Linux, Rust workspace, lean build, pure functions on strings.

## Root cause

Re-read by the filer on 2026-11-19 at `502a45131`:

- `parse_all_headings` (`src/tools/file_summary/file_summary.rs:217`) computes `fences_balanced` over the whole content (`:231`) and, when it is false, treats every fence line as text. `locate` (`text.rs:159`, the call at `:174`) and `resolve_section_range` (called at `:254`) use it, so `range.end_line`, and with it `old_section`, come from this scan.
- `drop_section` (`text.rs:74-85`) and `edit_in_section` (`:62-71`) hand the edit to the engine. `compute_section_end` (`src/tools/markdown/edit_markdown.rs:425`) computes `fences_balanced` over `lines[start_idx..]` (`:429-430`), the section onward, and its comment says it mirrors `parse_all_headings`. With a fence opened before the section and never closed, the two scans disagree whenever the part from the section onward is balanced.
- `boundary_level` (`src/memory/filter.rs:50`) takes the shallowest heading among `BOUNDARY_LEVELS` (`:25`, levels 2 to 6) over `content.lines()` through `heading_at` (`:32`), with no fence tracking. `topic_level` (`text.rs:128`) takes the same shallowest level from `parse_all_headings`, which skips fenced lines in a balanced document.

Consequence for the anchor step, read from the code and not run: `update_anchors_on_section_write` (`src/memory/anchors.rs:419-423`) takes the paths the removed section cited from `old_section`. A path cited only in the part that the engine removed and `old_section` does not show is not in `old_cited`, so its anchor is kept (the `else` arm) although its last citation left the topic.

## Evidence

The measurement above. The comment in `compute_section_end` ("Mirror parse_all_headings") states the intent the two scopes do not meet.

## Hypotheses tried

None beyond reading the code. Source of the finding: Task 2 review and the final review, `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/progress.md` (git-ignored). The measurement is the filer's.

## Fix

Fixed 2026-11-20 by the [[capability-proposals:CAP-14]] step-3 branch, merged into `experiments`. Ruling R4: one fence rule for every heading scan. Fences are tracked only when they balance over the whole text; when they do not balance, the fence lines are plain text. The shared helper is `code_lines` in `src/util/markdown_fence.rs`. It is called by `parse_all_headings` (`src/tools/file_summary/file_summary.rs`), `compute_section_end` and `find_consumed_subsections` (`src/tools/markdown/edit_markdown.rs`), `filter_sections` (`src/memory/filter.rs`, which passes the result to `boundary_level`) and `text_heading` (`src/memory/intent/text.rs`).

The record named one unfenced scan in the filter. The code had two (session log [[bug-fix-session-log:F-251]]). The first review of the fix then found a third scan that kept its own rule, `find_consumed_subsections` in `edit_markdown.rs`; it was moved in `24ca2963f` (review item M1).

Cost accepted: `edit_markdown`, a shared parser, now reads a document with an unclosed fence before the section by the whole document's balance, so its behaviour changes there. The `code_lines` helper allocates one `Vec<bool>` per call in `compute_section_end`; this was not measured.

## Tests added

In `src/util/markdown_fence.rs`: `code_lines_marks_delimiters_and_their_content_when_the_fences_balance`, `code_lines_marks_nothing_when_the_whole_text_does_not_balance`, `unclosed_fence_line_names_the_opener_left_open`. In `src/memory/filter.rs`: `filter_sections_a_fenced_shallower_heading_does_not_move_the_boundary`, `filter_sections_a_fenced_heading_at_the_boundary_level_stays_in_its_section`, `filter_sections_treats_fences_as_text_when_they_do_not_balance`. In `src/tools/markdown/tests.rs`: `find_consumed_subsections_reads_fences_by_the_whole_documents_balance`, `a_fence_left_open_before_the_section_unbalances_the_whole_document_for_the_section_end`. In `src/memory/intent/text.rs`: `drop_reports_exactly_the_removed_span_when_a_fence_before_the_section_is_unclosed`. In `src/memory/anchors.rs`: `a_drop_under_an_unclosed_fence_keeps_exactly_the_anchors_the_topic_still_cites` (the anchor mispruning the record read from the code).

Verified: the full local gate (`./scripts/gate.sh`) on the merge commit before the fast-forward, 2026-11-20: the FMT, CLIPPY, LEAN and DEFAULT lanes exit 0 and Python passes 2090 tests. Not covered by the local gate: the heavy Python suites, server-stack and the local ONNX path.

## Fix provenance

- **SHA:** `71697a9fc` (`experiments`)
- **patch-id:** `2a4a6234ceda`
- **SHA:** `24ca2963f` (`experiments`)
- **patch-id:** `627ef7fde343`

The two commits reached `experiments` through a no-fast-forward merge of the branch `fix/memory-intent-bugs-20261120`. The merge commit's own patch-id is not cited.

## Workarounds

Close any fence in a topic before using the section verbs on it; keep fenced blocks free of `##` lines.

## Resume

None. The bug is fixed.

## References

- `src/memory/intent/text.rs`, `src/tools/markdown/edit_markdown.rs`, `src/tools/file_summary/file_summary.rs`, `src/memory/filter.rs`, `src/memory/anchors.rs`
- `docs/issues/archive/2026-05-21-edit-markdown-last-heading-unaddressable.md` (why unbalanced fences are treated as text)
- `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`
