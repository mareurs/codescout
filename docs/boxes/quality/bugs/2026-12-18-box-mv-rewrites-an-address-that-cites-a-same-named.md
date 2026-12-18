---
kind: entry
status: open
title: box mv rewrites an address that cites a same-named collection of another repository
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: med
status_since: 2026-12-18
unverified: not reproduced on HEAD at filing; taken from the friction
anchors:
- src/librarian/lifecycle/relayout.rs sha256:24a8c94634bdbc57140ae287ca37cc9fb6edb8d255bc32f2a638cc4270116397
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
Cheapest first step: the dry run prints the line it would rewrite. Then list a qualified citation (names an external repository) as `by hand` instead of rewriting it.

## Tests added
None.

## Resume
Decide the signal for a foreign-repository citation; print the rewritten line in the dry run.
