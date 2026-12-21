---
kind: entry
status: in-force
title: When two measurements of one thing disagree, reconcile by re-running, never by explaining
anchors:
- docs/boxes/runtime/probes/readme.md sha256:376ad91d6a0a43ee879b145f3a633fe318b56a67560896620305fbf81f1caf1b
created: 2026-11-26
entry_kind: law
log:
- '2026-11-26 in-force created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-11-26 in-force confirmed codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-02-25
status_since: 2026-12-21
---

**When two measurements of one thing disagree, reconcile by RE-RUNNING, never by
explaining.** The four laws before this one ([[calibrate-against-a-known-good-instrument-on-the-overlap]], [[name-what-the-predicate-literally-counts-then-compare-that]], [[a-truncated-read-is-a-floor-never-a-count-and-a-zero-is]], [[a-predicate-supplied-from-memory-fails-silently-run-a]]) govern a single instrument's output. This one governs the
case none of them reaches: two numbers, both plausible, differing. Measured
2026-08-30 — two sessions counted the tests in `codescout-embed` that no gate
command runs and got **33** and **37**. The larger holder wrote "the tree gained
tests between us", which is cheap, plausible, and was **never checked**. A re-run
showed the tree had not changed: the gap was four `#[ignore]`d `ollama_*` tests
padding the total, so 37 is *compiled-but-unreached* and 33 is *live guards
lost* — two right answers to two different questions, and the explanation would
have buried both. **A discrepancy closed by a story nobody ran is worse than an
open one**, because the open one still has someone looking at it.

Make it structural rather than a virtue. The re-run that caught this happened
because the other party wanted to know if *they* had missed tests — self-interest,
not rigour — so a rule resting on either party's diligence is not the reliable
version. The reliable version is: disagreement triggers a command, not a sentence.

Two tells from the same day, both cheap and both nearly scanned past. **`exit_code`
survives `2>/dev/null`** — a misplaced `--list` (before `--`, where cargo rejects
it) printed `0`, `0`, `0` with `exit_code 1`, and the three zeros read exactly like
a measurement. And **a count including non-executing members is not a coverage
number**: `#[ignore]` had concealed a test that could not fail *that same morning*,
then inflated a number measuring what is guarded *that afternoon* — same attribute,
opposite direction, eight hours apart, walked into by the person who had just fixed
the first one.

## Reaffirmed

2026-11-26: The file it is anchored at changed in the move of the probes to boxes; the rule itself is unchanged.

2026-12-21: Checked docs/boxes/runtime/probes/readme.md diff (7df9d387c, 87bd69305 only removed template-duplicate sections and aligned summaries); this measurement law is unchanged.
