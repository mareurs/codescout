---
kind: entry
status: fixed
title: A box verb refusal counts lines in the entry body while naming the file, and an entry titled `# Now` gets a refusal no box verb can act on
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:aa3454c4-0a4b-4366-80af-78f3a68c2c28'
severity: low
status_since: 2026-11-22
unverified: CLEARED — both cases were reproduced on experiments by a failing test (part 1 before fad3f46e9, part 2 before 02411da25) and pass after the fixes; the step-3 reviewer was right on both.
---

## Summary

When a section verb refuses a write on a box entry, the refusal says "line N" and the scope prefix names the entry's file path. N counts lines of the entry body. The file also holds frontmatter, so the agent that opens the file finds the line the refusal means N plus the length of the frontmatter lines further down. Separately, an entry whose title is `# Now` gets a refusal that says the name is the document title and tells the agent to choose another name, and `now` and `close` fix their subject, so the agent cannot choose one.

## Symptom (Effect)

Found 2026-11-20 by the Opus reviewer of the step-3 branch.

1. A refusal on a box entry names the entry file path in its scope prefix and a "line N" counted in the body. The agent opens the file and sees the fence on line N plus the frontmatter's length.
2. An entry whose title is `# Now`: a box `now` or `close` refuses with "is the document title... choose another name". The verb fixes the subject `Now`, so no other name can be chosen. The case is exotic.

## Reproduction

Not run by the filer (see `unverified`). A permanent test belongs in `src/tools/memory/tests/intent.rs`: a box entry with a three-line frontmatter and an unclosed fence on body line 2, then `memory(action="now", box=...)`, asserting that the line in the refusal matches the line of the file. A second test for an entry titled `# Now`.

## Environment

Linux, Rust workspace, lean build; box entries stored as markdown files with frontmatter.

## Root cause

Read from the code by the reviewer, not re-read by the filer: the pure text layer in `src/memory/intent/text.rs` is box-agnostic and counts lines of the string it is given. The box layer (`src/memory/intent/boxes.rs`) hands it the entry body without the frontmatter and adds the file path to the scope prefix, without an offset.

## Evidence

The round-4 re-review of the step-3 branch, merged into `experiments` on 2026-11-20.

## Hypotheses tried

None beyond the review.

## Fix

Part 1 (the line numbers) is fixed in `fad3f46e9`: `rewrite_entry` (`src/memory/intent/boxes.rs`) puts `(line 1 of its body is line N of the file)` in the scope prefix, N read from the entry file (the body `doc(get)` returned, found after the frontmatter), so a blank line below the closing `---`, or none, is counted as the file has it. When the file cannot be read or does not hold the body, the scope makes no claim about lines. The decision verbs share `rewrite_entry`, so their refusals say it too.

Part 2 (an entry whose body has a `# Now` heading) is fixed in `02411da25`: `entry_section` (`src/memory/intent/boxes.rs`) returned the bare name when the entry had no section of that name, and `locate` (`src/memory/intent/text.rs`) refuses a bare name that is the `# ` title. When the only heading of that name is the title, `entry_section` now spells the name at the level the entry's sections have (`##` when it has none), so `replace_section` creates the section beside them and leaves the title as it is. `now`, `close`, `supersede` and `reaffirm` all name their section through `entry_section`, so all four are fixed.

## Tests added

Part 2: `a_name_the_entry_has_only_as_its_title_is_spelled_at_the_entry_s_section_level` in `src/memory/intent/boxes.rs` (four bodies, a title in markup among them; each spelled name creates the section through `replace_section`, the title kept; a section of that name wins over the title) and `now_on_an_entry_whose_body_has_a_title_named_now_creates_the_section` in `src/tools/memory/tests/intent.rs` (through `memory(action="now")`); both failed first, the second on the refusal. The pin `entry_section("# Now…", "Now") == "Now"` of `entry_section_spells_the_shallowest_level_the_entry_has_the_name_at` was the behavior that produced the refusal, and now reads `# Title` for the "absent" case. 534 `memory` and 360 `cli::boxes` tests pass; clippy is clean.

Part 1: `a_box_refusal_that_names_a_line_says_where_line_1_of_the_body_is_in_the_file` in `src/tools/memory/tests/intent.rs`, for a file with a blank line below the frontmatter and one without; it failed first on the missing sentence (the refusal named body line 7 and file line 7 was a blank line, the fence is on file line 18) and passes now. 532 `memory` tests pass. 

## Workarounds

Subtract the frontmatter's length from the file line, or search the file for the first unclosed fence. Name an entry anything other than `Now` or `Closed`.

## Resume

none.

## Fix provenance

- **SHA:** `fad3f46e90b3584e896dbc294b9300c9bfdbd4b1` (`experiments`) (part 1, the line numbers)
- **patch-id:** `1d485a0e2373b25c8e3d476d705aa6ff3ecc7f44`
- **SHA:** `02411da253abc05436117f8125eae25c0d7a3c33` (`experiments`) (part 2, the `# Now` title)
- **patch-id:** `d97d2cc71659ffc4cc46268d664312aa2f4dadf1`

## References

- `src/memory/intent/boxes.rs`, `src/memory/intent/text.rs`
- `docs/issues/archive/2026-11-19-a-section-subject-cannot-be-spelled-by-the-box-verbs-and-a-level-changing-add-moves-the-topics-section-level.md` (the fix that made the box verbs follow the entry's levels)
- `docs/trackers/issue-clusters/IC-24-value-correct-in-a-frame-its-name-does-not-state.md`

## Closed

Both parts are fixed and tested: the line numbers of a box refusal are located in the file (fad3f46e9), and a section verb on an entry whose body has a `# ` title of the same name creates the section (02411da25).
