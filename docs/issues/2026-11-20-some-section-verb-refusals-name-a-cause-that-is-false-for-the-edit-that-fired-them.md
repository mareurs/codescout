---
id: '44432694280576c5'
kind: bug
status: open
title: Some section-verb refusals name a cause that is false for the edit that fired them (fence and heading refusals in the memory section verbs)
owners:
- marius
tags:
- cluster/hint-composed-without-the-request
opened: 2026-11-20
severity: low
unverified: 'Not established: every input below was found by the Opus reviewer of the step-3 branch (round 4 message audit) and recorded in the SDD ledger of that branch (git-ignored, deleted with its worktree); the filer did not re-run them against `experiments`. Not tried: whether an agent is misled for more than one call (each refusal still lets the agent recover). No fix exists, so there is no regression test.'
---

# BUG: some section-verb refusals name a cause that is false for the edit that fired them

## Summary

The refusals of the memory section verbs (`add`, `edit`, `now`, `close`, `drop`) in `src/memory/intent/text.rs` say why a write was refused. For some inputs the named cause is not the one that fired: a refusal says the text "opens a code fence that it does not close" when the text closes a fence of the document, one says a fence line changed when no fence is involved, and one says the text "opens with a level-N heading" when a later line is the heading that splits. The agent can still recover each time, because the remedy sentence is true. The explanation it reads first is wrong.

## Class fit

Each refusal composes its cause from the text that was written, or from the check's own definition, and does not consult the document state that decided the outcome (the fences of the document, the line where the heading really is). That is the trait of this class: a causal explanation derived from one input and published as the cause of a refusal that another input decided. It differs from the class's other members in that the check is correct (it refuses the right writes); only the sentence naming the cause is composed from too little.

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

Not started. A design to start from: compute each cause from the same state that decides the refusal (the fence state of the document before and after, the line of the first splitting heading) and word it from that; or drop the cause from the arms that cannot know it and keep the true remedy sentence.

## Tests added

None. The bug is open.

## Workarounds

Follow the remedy sentence of the refusal: it is true for both stores (rewrite the whole topic with `memory(action="write")`, or the whole entry with `memory(action="edit", box=...)`).

## Resume

Add red tests that assert the refusal text for the inputs in Symptom 1 to 3, then fix `unclosed_refusal`, `split_refusal` and `heading_refusal` together, and correct the doc comment at `text.rs:787-791`.

## References

- `src/memory/intent/text.rs`
- `docs/issues/2026-11-19-a-same-level-heading-inside-the-text-of-a-section-verb-splits-the-section-and-new-section-reports-the-shortened-one.md` (the fix that added these refusals)
- `docs/trackers/issue-clusters/IC-22-hint-composed-without-the-request.md`
