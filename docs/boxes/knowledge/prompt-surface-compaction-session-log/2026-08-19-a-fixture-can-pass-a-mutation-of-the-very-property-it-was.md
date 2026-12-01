---
kind: entry
status: done
title: A fixture can pass a mutation of the very property it was written to pin — only applying the mutation shows it
closed: 2026-08-19
created: 2026-08-19
entry_kind: win
status_since: 2026-08-19
archived: 2026-12-01
---

## W-13 — A fixture can pass a mutation of the very property it was written to pin — only applying the mutation shows it

**Observed:** 2026-08-19, fixing a parity bug in `commit_like_hashes`
(`src/librarian/tools/doctor.rs`) an hour after shipping it in `375225cc`.

**Pattern:** When one fix carries two separable behaviours, mutate them **separately**, and
check which fixture each mutation kills. A fixture written for behaviour B can pass B's
mutation because some incidental property of the fixture masks it — and it will look like
coverage right up until the mutation is actually applied.

**Counterfactual:** The fix had two parts: skip fenced blocks, and pair backticks per line
instead of across the whole file. One fixture was written for both, built from the real
failing document. **M6a** (disable fence detection) killed it. **M6b** (pair globally over
the non-fenced text) did **not** — it passed, because once fences are removed that fixture's
remaining backticks happen to be *even*, so global and per-line pairing agree on it.

So the per-line half — the defence against a stray backtick in **prose**, where no fence can
help — had zero discriminating coverage while appearing fully covered. A second fixture
(`commit_like_hashes_confines_a_stray_prose_backtick_to_its_own_line`) exists only because
M6b was run rather than reasoned about; under the mutant it returns `[]` instead of the hash.

This is a step beyond the CLAUDE.md mutation rule as written. That rule answers *"do the
tests catch this?"*. This answers *"does the test I wrote FOR this property actually
discriminate it?"* — and a fixture drawn from a real failing document is exactly the kind
most likely to carry incidental properties that mask one of its own assertions, because it
was never designed, only copied.

**Confirming data points:**

1. This entry — M6b passed the fixture written to pin its property; caught only by applying it.
2. Pending: any future case where a mutation of a named behaviour leaves its own fixture green.

**Impact:** med — no shipped defect, because the mutation was applied. The counterfactual is
a silent coverage hole in a heuristic whose failure mode is a plausible number and no error,
which is precisely how the parity bug reached `master`-bound code in the first place.

**Promote-when:** a second instance. Then promote to CLAUDE.md as a clause on the existing
mutation rule: *when a change carries two separable behaviours, mutate each separately and
name which fixture died — a mutation that kills nothing has found a coverage hole, not a
redundant test.*

**Status:** validated — one datapoint, with the second fixture as its artifact.

**Index row:** | W-13 | 2026-08-19 | med | When one fix carries two separable behaviours, mutate them separately and name which fixture died | M6b passed the fixture written to pin its property — once fences were skipped that fixture's remaining backticks were incidentally even, so per-line pairing had zero discriminating coverage while looking fully covered | validated |
