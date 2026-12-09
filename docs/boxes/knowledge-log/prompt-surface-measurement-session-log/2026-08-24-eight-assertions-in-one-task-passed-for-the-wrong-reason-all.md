---
kind: entry
status: promoted
title: Eight assertions in one task passed for the wrong reason, all the same shape
closed: 2026-08-24
created: 2026-08-24
entry_kind: friction
status_since: 2026-08-24
archived: 2026-12-01
---

## F-8 — Eight assertions in one task passed for the wrong reason, all the same shape

**Valid:** invariant

**Observed:** 2026-08-23/24, across six fix rounds on the hidden-info fixture guard. Every
one was found by a reviewer or by mutation, never by the suite going red.

**When:** writing or reviewing any assertion, especially a guard over an invariant that
cannot be checked directly.

**Expected:** an assertion that names an invariant tests that invariant.

**Got:** eight that named the right invariant and measured something **adjacent** to it:

1. `test_answer_key_is_not_inside_the_fixture` called `build()`, which writes no JSON — only
   `main()` does. Both assertions trivially true while the key could have been written inside
   the tree the agent reads. **This guarded the hardest integrity invariant in the spec.**
2. `assert non_mod != planted_py` — two sets that always differ by ≥2 by construction.
3. The name-shape predicate `any(not SUFFIX_DIGITS.search(d.name))` matched **133 of 133**
   files, because `__init__` and CamelCase can never carry a digit suffix. Dead on the
   unmutated tree, not merely under mutation.
4. + 5. Two restored length-overlap counts — which the controller had ordered restored
   *specifically* to catch a regression — both passed under the very mutation they were
   restored to catch.
6. `_score` counted false positives excluding decoys while the precision beside it included
   them; the discrepancy reaches 8 on any filter catching a decoy, and that number was
   headed for a pre-registration.
7. The family guard itself passed green on an **emptied** predicate space: `real = 0.0`,
   every null best `0.0`, `0.0 >= 0.0` → p = 1.0 → pass, printing `worst … none` with
   nothing asserting on it.
8. Decoy 8's ground-truth symbol (`pricing-overview`) appeared nowhere in its file, so the
   decoy was unhittable and the precision-penalty set was really 7, not 8 — the existence
   test covered `sites` but not `decoys`.

**Probable cause:** an invariant that is awkward to observe directly gets tested through
whatever *is* observable nearby, and the substitution is invisible once written.

**Workaround that works:** the mutation question — *what one-character change to the
production code flips this red?* — caught all eight. Two structural guards followed: a
per-predicate **liveness floor** (`0 < matched < len(all)`), and a **space-size floor**, which
between them make cases 3 and 7 unrepresentable rather than merely detectable.

**Severity:** high — case 1 alone would have let the agent under test read the answer key,
which is the failure that discredited a 352-run, $650 gate at prime-radiant.

**Status:** promoted-to-permanent-docs — codescout memory `test-design-discipline` §
*EXECUTED is not TESTED*, with all eight listed and the shared shape named as its corollary.

**Promoted to:** codescout memory `test-design-discipline` § *EXECUTED is not TESTED*

**Fix idea / Pointer:** vocabulary from evener's coverage floor: code that *runs* is
EXECUTED, code whose *output is checked* is TESTED, and the gap is invisible in a green bar.

**Index row:** | F-8 | Eight assertions in one task passed for the wrong reason, all the same shape | promoted-to-permanent-docs |
