---
kind: entry
status: fixed
title: Some section-verb refusals name a cause that is false for the edit that fired them (fence and heading refusals in the memory section verbs)
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
severity: low
status_since: 2026-11-22
unverified: 'RESOLVED: cases 1, 2, 3a, 3c and the rename hint of case 4 were reproduced on the parent of f897457de with a probe test and are fixed in f897457de, each with a test that was red before; case 3b is accepted by the code, which is correct, and is kept as a guard. Not established: whether an agent is misled for more than one call; the allocation of code_lines in compute_section_end was not measured.'
---

## Summary

The refusals of the memory section verbs (`add`, `edit`, `now`, `close`, `drop`) in `src/memory/intent/text.rs` say why a write was refused. For some inputs the named cause is not the one that fired: a refusal says the text "opens a code fence that it does not close" when the text closes a fence of the document, one says a fence line changed when no fence is involved, and one says the text "opens with a level-N heading" when a later line is the heading that splits. The agent can still recover each time, because the remedy sentence is true. The explanation it reads first is wrong.

## Symptom (Effect)

Found 2026-11-20 by the message-truth audit of the step-3 review (round 4). Each case is a refusal that is right in outcome and wrong in cause:

1. `unclosed_refusal`, the arm that names a line. On the document `"## S\n\n```\ncode\n```"`, editing `code` to `code\n```` is refused with "opens a code fence on its line 2 that it does not close", although that line closes the document's fence.
2. `split_refusal`, the arm for a fence change. On an edit that turns a plain line into a heading with no fence involved (a line `x## y`, the edit `x` to the empty string), the refusal says "a fence line it adds or removes makes lines code or text". The doc comment of that arm, at `src/memory/intent/text.rs:787-791` on `e1dba7e10`, is false for the same class of input.
3. `heading_refusal`, for edits. (a) A `new_string` whose first line lands in the middle of a line (the text `a foo`, editing `foo` to `## x\n## y`) says it "opens with a level-2 heading", and `## y` is the heading that splits. (b) A heading in the text that is code inside a fence of the document is reported as a heading. (c) Promoting the section's own heading (`## S` to `# S`) says it "opens with a level-1 heading".
4. Cosmetic: the hint of `split_refusal` arm 2 suggests `drop` and `add` to rename a section, while an `edit` rename is accepted (harmless); the wording of the hint in the unbalanced arm 1.
5. Two residuals of the same review, not message defects. A `drop` that balances the topic's fences but hides no heading is also refused (for example `"# T\n\n## A\n\n```\n\n## B\n\n```\n```\n\n## C\n\nc\n"`, drop `A`): the accepted cost of the rule that a drop must not balance an unbalanced topic. And `code_lines` in `src/util/markdown_fence.rs` allocates a `Vec<bool>` per call in `compute_section_end`; this was not measured.

## Reproduction

Pure functions in `src/memory/intent/text.rs`, call `edit_in_section` (cases 1 to 3) with the documents and edits above and print the refusal text. A permanent test would sit beside `a_refusal_in_a_topic_whose_fences_do_not_balance_names_the_unclosed_fence`.

## Environment

Linux, Rust workspace, lean build, pure functions on strings; the box verbs show the same text through `memory(action="now"|"close"|"edit", box=...)`.

## Root cause

Read from the code by the reviewer, not re-read by the filer: `unclosed_refusal` judges the written text alone, with no look at the fences of the document around it. `split_refusal` picks its arm from whether the heading list changed and then words the fence arm for any change. `heading_refusal` reports the first line of the text, not the line of the heading that fired.

## Evidence

The message audit in the round-4 re-review of the step-3 branch (reviewer probes C, D, D2, B and F). The branch merged into `experiments` on 2026-11-20.

## Hypotheses tried

None beyond the audit.

## Fix

Fixed in `src/memory/intent/text.rs`: `unclosed_refusal` says a fence line has no partner in the text (true whether it opens or closes a fence); `split_refusal` checks the section's own heading first, then names the first heading of the result inside the section's extent (by its line in the text, or by its line in the result when the text joins the lines around it into the heading), and keeps the fence cause only when no heading entered the section; `text_heading` is gone. The design considered: compute each cause from the same state that decides the refusal (the fence state of the document before and after, the line of the first splitting heading) and word it from that; or drop the cause from the arms that cannot know it and keep the true remedy sentence.

## Tests added

In `src/memory/intent/text.rs`: `a_fence_line_that_closes_a_fence_of_the_document_is_not_said_to_open_one` (case 1), `an_edit_that_leaves_a_heading_by_joining_lines_names_that_heading_not_a_fence` (case 2), `a_text_whose_first_line_lands_mid_line_is_refused_for_the_heading_that_splits` (case 3a), `promoting_the_sections_own_heading_is_refused_as_a_change_of_that_heading` (case 3c and the rename hint of case 4), `a_heading_in_the_text_that_is_code_in_a_fence_of_the_document_is_accepted` (case 3b, a guard that passed before the fix). The first four were red before the fix, on assertions. Mutations of the index match, the extent test and the hint were each killed by at least one test. Not done: the `drop` residual of case 5 (accepted cost) and the allocation of `code_lines` (not measured).

## Workarounds

Follow the remedy sentence of the refusal: it is true for both stores (rewrite the whole topic with `memory(action="write")`, or the whole entry with `memory(action="edit", box=...)`).

## Fix provenance

- **SHA:** f897457de (experiments)
- **patch-id:** 3010937054fd1e60b728d6b9545a921e7e86ddf3

## Resume

Add red tests that assert the refusal text for the inputs in Symptom 1 to 3, then fix `unclosed_refusal`, `split_refusal` and `heading_refusal` together, and correct the doc comment at `text.rs:787-791`.

## References

- `src/memory/intent/text.rs`
- `docs/issues/archive/2026-11-19-a-same-level-heading-inside-the-text-of-a-section-verb-splits-the-section-and-new-section-reports-the-shortened-one.md` (the fix that added these refusals)
- `docs/trackers/issue-clusters/IC-22-hint-composed-without-the-request.md`

## Closed

Fixed in f897457de: the refusals of cases 1 to 3 and the hint of case 4 now name the cause that fired; tests and mutation checks in the entry.
