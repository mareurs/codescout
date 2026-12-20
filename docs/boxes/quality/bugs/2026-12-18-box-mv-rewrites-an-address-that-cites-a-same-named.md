---
kind: entry
status: fixed
title: box mv rewrites an address that cites a same-named collection of another repository
anchors:
- src/librarian/lifecycle/relayout.rs sha256:24a8c94634bdbc57140ae287ca37cc9fb6edb8d255bc32f2a638cc4270116397
closed: 2026-12-20
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-20 open -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-20 landed -> fixed codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: med
status_since: 2026-12-20
unverified: not reproduced on HEAD at filing; taken from the friction
---

**From friction:** 2026-12-13-box-mv-rewrites-an-address-that-cites-a-same-named

## Summary
`box mv <old> <new>` rewrites every citation of the old address, including citations that name a same-named collection of another repository. The dry run shows only a count per file, so an agent can commit wrong citations.

## Symptom
Dry run of `codescout box mv context-engineering/architecture context-engineering/composition` listed two documents (3 citations) that name `context-engineering/architecture` of an external consumer repository ("The external consumer repository solved this with a box, `context-engineering/architecture`"). `--apply` rewrote them.

## Reproduction
Cite `<box>/<collection>` in a sentence about another repository, then run `box mv` on that address with and without `--apply`. Not reproduced on HEAD at filing.

## Root cause
The address rewrite lives in `rewrite_body` and `Rewriter` in src/librarian/lifecycle/relayout.rs, shared with other callers. A signal that a line names another repository (a `<repo>:` prefix, or the word repository near the address) is a text heuristic; a wrong guess leaves a real citation unrewritten, so the signal is a design choice.

## Evidence
The reporter restored both files from HEAD by hand and committed without them.

## Fix

Landed in `3d365aec1` (merge `f40685dad`), in `src/cli/boxes/mv.rs` only. `rewrite_body` and `Rewriter` are untouched, so the other callers keep their behaviour.

`plan` runs `keep_foreign_lines` on each markdown file after `rewrite_body`: a changed line that `names_another_repository` says is about another repository is put back as it was, and listed `by hand <path>:<line>: names another repository; left as it is`. The dry run and `--apply` share the plan, so both show it.

The signal (the design choice of this bug): the whole word `repository`, `repositories` or `repo` on the line, not led by `this`, `our`, `my`, `same` or `current`, and not part of a name (`repo-name`, `repo.md`, `a/repo`, `a_repo`). Measured on this repository before the choice: 1864 lines cite a box address; a plain keyword match flagged 116 (file names such as `response-repo-name` among them), the whole-word signal 76, and 25 of those lead with `this` or `our`. About 51 remain, most of them about this repository in other words, so the signal is noisy. A wrong guess costs one hand edit that the output names; a wrong rewrite stays silent.

Not done: the dry run does not print the rewritten line of every citation (one line per citation costs tokens on a large move); only a line it leaves is named by its number. A `<repo>:` qualifier before an address is not a signal.

## Tests added

- `a_line_names_another_repository_by_the_whole_word_only`: ten lines, the whole word, the lead words and the name parts.
- `a_citation_in_a_line_about_another_repository_is_left_and_listed`: a file with three citation lines (this repository, another repository, plain); the dry run counts 2 and lists line 7; `--apply` rewrites lines 6 and 8 and keeps line 7.

Mutations, each restored from a copy: a keep step that never fires fails the second test; a signal that ignores `this` and `our` fails both.

## Resume

Landed. Open parts: a `<repo>:` qualified citation is not a signal; the same blind rewrite exists in `box repoint` (bug `box-repoint-rewrites-a-history-sentence-and-a-pointer-to-a`), which this change does not touch. If the 3% noise annoys, the signal can narrow to a line where the address follows the word within the same clause.

## Closed

Fixed by 3d365aec1 (merge f40685dad): keep_foreign_lines in src/cli/boxes/mv.rs:344/:440 leaves and lists a line that names another repository, for dry run and --apply. Tests a_line_names_another_repository_by_the_whole_word_only (:828) and a_citation_in_a_line_about_another_repository_is_left_and_listed (:854). Residual: the signal is a text heuristic; box repoint has the same blind rewrite (its own entry).
