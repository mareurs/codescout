---
kind: entry
status: dropped
title: 'Test-Design Discipline: Assert on the cause, not error-presence (discriminating tests)'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

A test asserting only "an error occurred" (`err.downcast_ref::<X>().is_some()`, `is_err()`)
is NON-discriminating when >1 code path raises the same error type — deleting the code under
test can leave the test green. Stage-2 example: a worktree-cites guard test passed even with
the guard deleted (the error then came from cite-resolution failure). Assert on the specific
cause (message substring / error variant / field), and ask: "would this test still pass if
the code it targets were deleted or inverted?"

### Corollary: a composite fixture cannot pin the one character that matters

2026-08-08 (F-21's sibling, PR #10). `tee_path_is_safe` allowlists the characters permitted in
a tee target that is then interpolated **single-quoted** into a shell command. That quoting is
unescapable only while `'` is excluded — so `'`-exclusion is the whole invariant. The suite's
only `'`-bearing fixture was `"/tmp/x'; rm -rf /; echo '"`, which also carries `;` and a
space: admit `'` to the allowlist and all eleven assertions stay green, because that string is
still rejected on `;`. The PR under review was the one widening that allowlist.

Rule: when a test rejects a *class*, add one fixture per member whose individual exclusion is
load-bearing, isolated from every other reason to reject.

**Part of:** [[test-design-discipline-review-lenses]]

### Closed

Archived 2026-12-14 at the operator's word; the sections EXECUTED is not TESTED and indeterminate are kept as their own entries. The examples of this section come from the old catalog (2026-07-17): dst_ref is no longer in src, resolve_cite_ref still is. The ideas are not written in docs/conventions or knowledge/laws under these terms (searched 2026-12-14); that docs/conventions/testing-discipline.md covers some of them in other words was estimated by term counts, not read line by line.
