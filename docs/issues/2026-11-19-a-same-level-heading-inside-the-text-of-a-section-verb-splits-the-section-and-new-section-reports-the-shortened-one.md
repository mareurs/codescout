---
id: 23e85f530d52b5b7
kind: bug
status: open
title: A same-level heading inside the text of `add`, `edit` or `now` splits the section, and `new_section` reports the shortened one
owners:
- marius
tags:
- cluster/guard-narrower-than-its-name
opened: 2026-11-19
severity: medium
unverified: 'Not established: whether the anchor step (`update_anchors_on_section_write`, `src/memory/anchors.rs:419-423`) leaves a wrong anchor after such a split, which is read from the code (it takes `old_section` and `new_section` from `SectionChange`) and was not run; whether a box `now` through the MCP tool, not through the pure functions, behaves the same (the measurement in Symptom applies `replace_section` twice, which is what `box_now` does to an entry body at `src/memory/intent/boxes.rs:349`, but the tool was not called); whether adding a sibling section through `edit`''s `new_string` is a use someone wants (the module text says `edit` replaces text inside the section); CRLF documents and headings inside code fences in the written text were not tried. No fix exists, so there is no regression test.'
---

# BUG: a same-level heading inside the text of `add`, `edit` or `now` splits the section, and `new_section` reports the shortened one

## Summary

`replace_section` (`src/memory/intent/text.rs`) refuses a body whose first line is a heading of the section's own level, because that "would split the section". A same-level or shallower heading on any later line passes, and `append_to_section` and `edit_in_section` have no such check at all. The text becomes a new sibling section, and `SectionChange.new_section` then holds only the part above the new heading. On a box entry, the next `now` replaces only that short part and keeps the rest as a stray section.

## Class fit

The guard says in its refusal that it prevents a body that "would split the section", but its code tests one line, the first, of the text. Every other line of the text, and two of the three functions that write caller text into a section, are outside it, and the guard's green result on the first-line case is what makes the section look protected. That is the trait of this class: a guard narrower than the property its name states. It differs from the class's other members in that the narrowing is by position (first line versus any line) and by entry point (one of three), not by a missing input type.

## Symptom (Effect)

Measured 2026-11-19 (probe below). The document is `# T\n\n## Now\n\nold\n\n## Other\n\nkeep\n`.

`replace_section(doc, "Now", "first line\n\n## Injected\n\ntail")` answers ok, with

```
content     = "# T\n\n## Now\n\nfirst line\n\n## Injected\n\ntail\n\n## Other\n\nkeep\n"
new_section = "## Now\n\nfirst line\n\n"
```

`new_section` stops before `## Injected`; the text the caller wrote is partly outside it. A second `replace_section(content, "Now", "fresh")` (what a second box `now` does) gives

```
"# T\n\n## Now\n\nfresh\n\n## Injected\n\ntail\n\n## Other\n\nkeep\n"
```

so `## Injected` and `tail` stay, though the caller meant to replace the whole state.

`append_to_section(doc, "Now", "para\n\n## Injected2\n\nmore")` gives `new_section = "## Now\n\nold\n\npara\n\n"`, and `edit_in_section(doc, "Now", "old", "new\n\n## Injected3\n\nz")` gives `new_section = "## Now\n\nnew\n\n"`. Neither call is refused.

## Reproduction

Measured 2026-11-19 on the branch `feat/memory-intent-core-20261119` at `502a45131`, with a scratch test appended to `src/memory/intent/text.rs` (not committed; removed after the run, `git status` clean afterwards) that called the three functions above and printed `content` and `new_section`:

```
TMPDIR=/var/tmp/sdd-bugs scripts/with-slot.sh cargo nextest run --workspace --no-default-features --no-capture -E 'test(probe_items_1_2_3)'
```

A permanent version is a unit test beside `replace_section_refuses_a_body_that_would_swallow_the_heading` in `src/memory/intent/text.rs`.

## Environment

Linux, Rust workspace, lean build (`--no-default-features`), pure functions on strings, no MCP transport.

## Root cause

Re-read by the filer on 2026-11-19 (`src/memory/intent/text.rs` at `502a45131`):

- `splice_body` (`:421`) holds the guard: `body.lines().next().and_then(heading_level) == Some(range.level)` (the refusal text "which would split the section" is at `:433`). Only the first line is looked at, and only equality with the section's own level is refused, not a shallower level.
- `splice_paragraph` (`:388-406`), used by `append_to_section`, has no check.
- `edit_in_section` (`:62-71`) hands `new_string` to `perform_scoped_edit` with no check; the measurement above shows the engine does not refuse it either.
- `change` (`:469-481`) computes `new_section` as the text from the original heading line to `h.end_line` of the heading `parse_all_headings(&content)` finds at that line. `end_line` ends before the next heading of the same or a shallower level, which is the injected one.

Read from the code and confirmed by the measurement above. The effect on box `now` follows from `box_now` (`src/memory/intent/boxes.rs:349`), which calls `replace_section(body, "Now", content)` on the entry body.

## Evidence

The measurement above (the probe printed the strings quoted). The module comment of `text.rs` and the refusal text promise that the verbs do not split a section; the code checks one line.

## Hypotheses tried

None beyond reading the code. Source of the finding: Task 1 review (minor M4) and the final review of the branch, `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/progress.md` (git-ignored).

## Fix

Not started. A design to start from: refuse text that holds, outside a code fence, a heading of the section's level or shallower on any line, in all three entry points, with the existing refusal and its hint ("start the body with text, or with a deeper heading"). Whether to refuse or to accept and report the whole written text as `new_section` is the operator's call; accepting would keep a split but make the answer agree with the file.

## Tests added

None. The bug is open.

## Workarounds

Write section text without lines that start with `##` (or the section's own level, or shallower); use deeper headings inside a section.

## Resume

Add a red test in `src/memory/intent/text.rs` for the three entry points with text `"x\n\n## Y\n\nz"` that expects a refusal (or `new_section` equal to the whole written text, per the operator's choice), then fix `splice_body`, `splice_paragraph` and `edit_in_section` together. Check `docs/issues/2026-11-19-two-section-parsers-disagree-on-fences-in-the-memory-section-verbs-and-the-sections-filter.md` first: it concerns the same functions.

## References

- `src/memory/intent/text.rs`, `src/memory/intent/boxes.rs`, `src/memory/anchors.rs`
- `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/trackers/capability-proposals.md` `CAP-14`
- `docs/adrs/2026-08-27-negative-results-name-their-scope.md`
