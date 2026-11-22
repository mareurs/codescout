---
kind: entry
status: open
title: A box verb refusal counts lines in the entry body while naming the file, and an entry titled `# Now` gets a refusal no box verb can act on
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'Not established: both cases come from the Opus reviewer of the step-3 branch (SDD ledger, git-ignored and deleted with its worktree); the filer did not run either against `experiments`, and did not re-read the box layer for where the scope prefix is built. No fix exists, so there is no regression test.'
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

Part 2 (an entry whose body has a `# Now` heading) is not examined and not fixed. Either refuse with a remedy a box verb can follow, or let the verb read the section named in a way that does not collide with the title.

## Tests added

Part 1: `a_box_refusal_that_names_a_line_says_where_line_1_of_the_body_is_in_the_file` in `src/tools/memory/tests/intent.rs`, for a file with a blank line below the frontmatter and one without; it failed first on the missing sentence (the refusal named body line 7 and file line 7 was a blank line, the fence is on file line 18) and passes now. 532 `memory` tests pass. Part 2: none.

## Workarounds

Subtract the frontmatter's length from the file line, or search the file for the first unclosed fence. Name an entry anything other than `Now` or `Closed`.

## Resume

Add the two tests in Reproduction, then fix the box layer in `src/memory/intent/boxes.rs`. Read `docs/trackers/ledgers/bugs/2026-11-22-some-section-verb-refusals-name-a-cause-that-is-false-for.md` first: it concerns the same refusals.

## References

- `src/memory/intent/boxes.rs`, `src/memory/intent/text.rs`
- `docs/issues/2026-11-19-a-section-subject-cannot-be-spelled-by-the-box-verbs-and-a-level-changing-add-moves-the-topics-section-level.md` (the fix that made the box verbs follow the entry's levels)
- `docs/trackers/issue-clusters/IC-24-value-correct-in-a-frame-its-name-does-not-state.md`
