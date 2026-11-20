---
id: 391cc4ffa4abbb8b
kind: bug
status: open
title: 'Two section parsers disagree on fences: the memory section verbs and the `sections=` filter read different section extents from one document'
owners:
- marius
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
opened: 2026-11-19
severity: low
unverified: 'Not established: the anchor mispruning in `## Root cause` is read from the code and was not run; whether real topics hold an unclosed fence before a section (it is the unusual case); whether `edit` (not only `drop`) shows a wrong `old_section` in a way a caller sees; the `sections=` case was measured on the pure function `filter_sections`, not through `memory(action="read", sections=...)`. No fix exists, so there is no regression test.'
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

Not started. The two section parsers and the filter need one definition of "inside a fence". The lowest-risk first step is to give `compute_section_end` and `parse_all_headings` the same scope, then make `boundary_level` skip fenced lines the way `topic_level` does; a document with an unclosed fence is the case both have to be tested on. Whether to refuse the verbs on a document with an unbalanced fence instead is the operator's call.

## Tests added

None. The bug is open.

## Workarounds

Close any fence in a topic before using the section verbs on it; keep fenced blocks free of `##` lines.

## Resume

Add red tests in `src/memory/intent/text.rs` (the `drop_section` document above: `old_section` equals the removed span) and in `src/memory/filter.rs` (the `###` document above: `sections=["A"]` matches), then align the scopes. Check `docs/issues/2026-11-19-a-same-level-heading-inside-the-text-of-a-section-verb-splits-the-section-and-new-section-reports-the-shortened-one.md` first: it concerns the same module.

## References

- `src/memory/intent/text.rs`, `src/tools/markdown/edit_markdown.rs`, `src/tools/file_summary/file_summary.rs`, `src/memory/filter.rs`, `src/memory/anchors.rs`
- `docs/issues/archive/2026-05-21-edit-markdown-last-heading-unaddressable.md` (why unbalanced fences are treated as text)
- `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/adrs/2026-08-27-negative-results-name-their-scope.md`
