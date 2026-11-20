---
id: '4f32745b1f55d5c7'
kind: bug
status: open
title: A box verb refusal counts lines in the entry body while naming the file, and an entry titled `# Now` gets a refusal no box verb can act on
owners:
- marius
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
opened: 2026-11-20
severity: low
unverified: 'Not established: both cases come from the Opus reviewer of the step-3 branch (SDD ledger, git-ignored and deleted with its worktree); the filer did not run either against `experiments`, and did not re-read the box layer for where the scope prefix is built. No fix exists, so there is no regression test.'
---

# BUG: a box verb refusal counts lines in the entry body but names the file, and an entry titled `# Now` gets a refusal that no box verb can act on

## Summary

When a section verb refuses a write on a box entry, the refusal says "line N" and the scope prefix names the entry's file path. N counts lines of the entry body. The file also holds frontmatter, so the agent that opens the file finds the line the refusal means N plus the length of the frontmatter lines further down. Separately, an entry whose title is `# Now` gets a refusal that says the name is the document title and tells the agent to choose another name, and `now` and `close` fix their subject, so the agent cannot choose one.

## Class fit

The line number is right in one coordinate frame (the body) and is published next to a file path that names another (the whole file, frontmatter included), so a reader who follows the path reads the wrong line. That is the trait of this class: a value correct in a frame that its name does not state. It differs from the class's other members in that both frames are lines of one markdown file, and the offset between them is the length of the frontmatter, which is known to the code that builds the message.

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

Not started. Either add the frontmatter's line count to the line number the box layer reports, or say "line N of the entry body" in the message. For the `# Now` case, refuse with a remedy a box verb can follow, or let the verb read the section named in a way that does not collide with the title.

## Tests added

None. The bug is open.

## Workarounds

Subtract the frontmatter's length from the file line, or search the file for the first unclosed fence. Name an entry anything other than `Now` or `Closed`.

## Resume

Add the two tests in Reproduction, then fix the box layer in `src/memory/intent/boxes.rs`. Read `docs/issues/2026-11-20-some-section-verb-refusals-name-a-cause-that-is-false-for-the-edit-that-fired-them.md` first: it concerns the same refusals.

## References

- `src/memory/intent/boxes.rs`, `src/memory/intent/text.rs`
- `docs/issues/2026-11-19-a-section-subject-cannot-be-spelled-by-the-box-verbs-and-a-level-changing-add-moves-the-topics-section-level.md` (the fix that made the box verbs follow the entry's levels)
- `docs/trackers/issue-clusters/IC-24-value-correct-in-a-frame-its-name-does-not-state.md`
