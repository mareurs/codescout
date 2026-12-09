---
kind: entry
status: validated
title: Exercise the shipped binary end-to-end, not only the suite
closed: 2026-08-13
created: 2026-08-13
entry_kind: win
status_since: 2026-08-13
archived: 2026-11-28
---

## W-5 — Exercise the shipped binary end-to-end, not only the suite

**Observed:** 2026-08-13, verification pass over a branch that was already reviewed,
merge-approved, and green.

**Pattern:** After the suite passes, run the actual release binary through the actual user
journey in an isolated sandbox, and **verify the artifact it produced** (here: the stored
`vec0` dimension) rather than its exit code.

**Counterfactual:** 3701 passing tests, a clean clippy, and a whole-branch review that said
"merge as-is" could not see that `guard_local_model_with_url`'s predecessor guard was
unreachable from the retrieval path — because the crate-level test of that guard passes,
and nothing asserted it at the seam. The feature's core safety property (a restricted host
does not touch the network) was inverted, and the observable signature of the failure was
**exit 0 with no warning**. One binary run found it in minutes. Without this pass the branch
ships with its headline guarantee failing open.

**Confirming data points:**
1. This session — the url/local-dir defect, invisible to the suite, obvious to the binary.
2. [[knowledge-log-local-onnx-embedding-session-log:F-1]] / [[knowledge-log-local-onnx-embedding-session-log:W-2]] (same work stream) — guards deletable with the suite green; same root shape,
   found by mutation rather than by running anything.

**Impact:** high — it is the difference between "the tests pass" and "the feature does what
it promises".

**Promote-when:** a second work stream finds a seam-level defect this way. At two datapoints,
promote to CLAUDE.md's ship sequence as an explicit step: *before integrating a
behaviour-bearing branch, run the release binary through the user journey and verify the
artifact it produced, not its exit code.*

**Status:** validated — single strong datapoint, defect found and fixed at `38e0980b`.

**Index row:** | W-5 | 2026-08-13 | high | Exercise the shipped binary end-to-end, not only the suite | 3701 passing tests could not see a guard unreachable from the only path that matters; one release-binary run did | validated |
