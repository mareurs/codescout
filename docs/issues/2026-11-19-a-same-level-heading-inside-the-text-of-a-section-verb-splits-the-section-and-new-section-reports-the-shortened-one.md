---
id: '23e85f530d52b5b7'
kind: bug
status: fixed
title: A same-level heading inside the text of `add`, `edit` or `now` splits the section, and `new_section` reports the shortened one
owners:
- marius
tags:
- cluster/guard-narrower-than-its-name
closed: 2026-11-20
opened: 2026-11-19
severity: medium
unverified: 'Not established after the fix: CRLF documents were not tried; the section verbs were exercised through the pure functions and, for the box `now` and `close` refusals, through the MCP tool (`now_that_would_balance_an_entrys_fences_names_the_box_edit_remedy`), but `memory(action="add"|"edit")` on a topic was not called end to end for the new refusals. The heavy Python suites, server-stack and the local ONNX path are outside the local gate (CI covers them).'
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

Fixed 2026-11-20 by the [[capability-proposals:CAP-14]] step-3 branch, merged into `experiments`. The operator's call in the first draft of this section (refuse or accept) was settled as refuse. Rulings:

- **R1.** A text that would split its section is refused on all four write paths: `add` of a missing section, `append_to_section`, `replace_section` and `edit_in_section`. `check_whole` compares the heading list outside the written section before and after the write, so a same-level or shallower heading on any line is refused, not only on the first. A heading inside a closed fence of the text is accepted.
- **Fences.** A write that would turn a balanced topic into one with an unbalanced fence is always refused. A write that would balance an unbalanced topic is refused too (revised ruling b): the code cannot tell which fence is the stray one, and each repair rule that was tried let a sibling heading vanish. A write that keeps an unbalanced topic unbalanced and changes no heading outside the section is accepted. The extent of the section must grow by exactly the lines written (ruling d). `drop_section` refuses when it would balance an unbalanced topic.
- **Remedy.** Every fence refusal names a call that exists: rewrite the whole topic with `memory(action="write")`, or the whole entry with `memory(action="edit", box=...)`.

Cost accepted: an agent with a topic whose fences do not balance cannot repair it through the section verbs and must resend the topic with `write`. A drop that balances the fences but hides no heading is refused for the same reason.

## Tests added

Unit tests in `src/memory/intent/text.rs`: `append_to_an_existing_section_refuses_text_with_a_same_level_heading_on_any_line`, `add_of_a_missing_section_refuses_text_with_a_heading_at_its_level`, `add_of_a_missing_section_refuses_a_shallower_heading_on_a_later_line`, `replace_refuses_a_same_level_or_shallower_heading_on_a_later_line`, `replace_refuses_a_first_line_heading_shallower_than_the_section`, `edit_refuses_a_new_string_with_a_same_level_heading`, `a_heading_inside_a_closed_fence_in_the_text_is_accepted`, `a_text_that_leaves_a_fence_open_is_refused_on_every_path`, `a_section_write_that_would_balance_the_topics_fences_is_refused`, `a_drop_that_keeps_the_fence_balance_is_accepted`, `an_edit_that_removes_one_fence_line_of_a_block_is_refused`, `an_edit_that_demotes_the_sections_heading_is_refused_naming_the_heading`, `a_repair_that_would_hide_a_sibling_inside_another_is_refused`, `a_balanced_fence_block_written_inside_a_fence_of_the_topic_is_refused`, `closing_a_fence_early_that_hides_a_heading_outside_is_refused`, `a_fence_change_that_swaps_a_heading_for_its_twin_is_refused_by_the_extent`, `a_fence_change_that_ends_the_section_early_on_a_twin_is_refused_by_the_extent`, `a_text_whose_fence_pairs_with_one_opened_elsewhere_is_refused`, `a_text_with_a_fence_block_grows_its_section_by_its_lines`, `a_refusal_in_a_topic_whose_fences_do_not_balance_names_the_unclosed_fence`, `a_level_6_section_offers_no_deeper_heading`.

In `src/memory/intent/topic.rs`: `a_topic_drop_that_would_balance_the_fences_is_refused_and_writes_nothing`. Through the MCP tool, in `src/tools/memory/tests/intent.rs`: `now_that_would_balance_an_entrys_fences_names_the_box_edit_remedy`.

Verified: the full local gate (`./scripts/gate.sh`) on the merge commit before the fast-forward, 2026-11-20: the FMT, CLIPPY, LEAN and DEFAULT lanes exit 0 and Python passes 2090 tests. Not covered by the local gate: the heavy Python suites, server-stack and the local ONNX path.

## Fix provenance

- **SHA:** `2fe91693c` (`experiments`)
- **patch-id:** `590f0625c1b0`
- **SHA:** `ca43ab919` (`experiments`)
- **patch-id:** `d9b54f598d8c`
- **SHA:** `b721ef74c` (`experiments`)
- **patch-id:** `666ab2c0148e`
- **SHA:** `52475eb96` (`experiments`)
- **patch-id:** `7ca7767ef5fa`
- **SHA:** `e1dba7e10` (`experiments`)
- **patch-id:** `4e5af3a7830d`

The five commits reached `experiments` through a no-fast-forward merge of the branch `fix/memory-intent-bugs-20261120`. The merge commit's own patch-id is not cited.

## Workarounds

Write section text without lines that start with `##` (or the section's own level, or shallower); use deeper headings inside a section.

## Resume

None. The bug is fixed. Open follow-ups from the reviews of this fix are filed as separate bug records (some refusals name a false cause; box-path line numbers).

## References

- `src/memory/intent/text.rs`, `src/memory/intent/boxes.rs`, `src/memory/anchors.rs`
- `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/trackers/capability-proposals.md` `CAP-14`
- `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`
