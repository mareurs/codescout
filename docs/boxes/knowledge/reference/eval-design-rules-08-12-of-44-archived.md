---
kind: entry
status: dropped
title: Eval design rules 08-12 of 44 (archived)
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Moved from the topic `eval-design` on 2026-12-14.** Archived on the same day.

## Controls: you need a floor and a ceiling, and each must target the BINDING constraint

Three controls, and most evals ship only the middle one:

- **Positive (ceiling)** — a hint that must lift the score. Proves the instrument can
  register a hit.
- **Noise (tie)** — two identical configurations at different paths must tie. Proves path
  and launch order do not leak.
- **Negative (floor)** — a run with the capability removed must score ~0. Proves the
  **capability** produces the score, not the task's guessability.

The floor is the one usually missing and often the most informative: if agents can score
well with *no tools at all*, the eval is measuring naming conventions and priors, and every
comparison above it is contaminated.

**A control that does not target the binding constraint proves nothing.** Measured
2026-08-25: a positive control hinted at the definition site — a *recall* hint — while
recall was already saturated at 1.0000 in every arm. It scored **identical** to the
uncontrolled arm and the gate failed, not because the instrument was broken but because the
hint had nothing left to lift. Re-check which dimension actually binds *after every fixture
change*; the repair above moved the constraint from recall to precision in one round.

**Until the ceiling control fires, a near-null reading is unvalidated.** An instrument never
shown to respond to a known signal cannot be trusted when it reports no signal.

## Uniform results are the loudest signal an eval can emit

Twelve runs scoring identically to four decimal places is not weak evidence of no effect; it
is strong evidence of **no measurement**. Treat any suspiciously uniform result as an
instrument fault until disproven, and disprove it with two specific checks:

1. **Are the underlying artefacts distinct?** Hash the raw answers. Twelve distinct hashes
   converging on one score is a real finding; one hash twelve times is a stuck harness.
2. **Did the arms actually differ?** Read the tool traces. Two arms that were supposed to
   have different capabilities and show the same tool list were never separate arms.

Both checks are seconds of work and they decide whether the number is reportable at all.

## A number can be real and still describe the wrong subject

The dangerous measurement error is never a wrong number — it is a correct number about
something other than the claim. Five instances in one session (2026-08-25), none of which
errored and four of which looked entirely plausible:

- a `grep -n` line offset **in a JSON tool buffer**, read as a source line;
- a measurement taken on a working tree with **a live mutation** applied;
- a **CLI error envelope** parsed as a model answer, scoring a never-run as a content miss;
- a **tail of an alphabetical concatenation**, reported as the file that just changed;
- a streamed **`init` envelope**, read as proof a run succeeded — only the terminal
  `result` object carries `is_error`.

**Name the surface a number came from before you use it.** Tool responses routinely carry
two coordinate systems at once — source ranges *and* buffer offsets, start events *and*
terminal events — formatted alike and unlabelled.

**What catches it:** a domain constraint making the value *impossible* rather than merely
surprising (`runs: 2` means a third verdict cannot exist); and re-deriving through one
audited instrument instead of reading numbers off whatever surface is nearest.

## An ANCHORED eval ceilings — naming the target supplies the doubt

If the prompt names what to find ("find every place that reads the tax rate"), the
eval measures retrieval *given* that a search was triggered. That capability is not
the bottleneck, so the arm saturates.

Measured twice on this machine, independently:

- A sealed needle-in-a-haystack harness (needle drawn by `/dev/urandom` from 60
  candidates, five blind subagents, byte-identical prompts): **5/5 exact** on
  name + value + `path:line`, **0** line drift under an off-by-one-is-a-miss rule,
  **5/5 correctly CERTAIN**, mean **5.8 tool calls**. Conclusion recorded at the
  time: *"Retrieval is healthy; triggering retrieval is what's broken. Suspicion is
  the scarce resource, not capability."*
- The hidden-info eval, 2026-08-25: recall **1.0000 in 11 of 12 runs**.

**The failure population is the inverse of what an anchored eval scores.** Of 51
failures reconstructed from real transcripts: **36 confident wrong answers vs 4 pure
misses**. Recall measures misses. And **0 of the 51** were caught by unaided
self-review — 22 by execution, 12 by the human, 10 by an external reviewer.

**The corollary that closes the design space:** anchored + findable = ceiling;
anchored + unfindable = floor (twelve agents once unanimously and *correctly*
declined an impossible band). **There is no discriminating middle inside the
anchored paradigm**, so no negative test can be built there. To get failure, the
prompt must NOT name the target: give a task whose *completion* needs the fact, plant
a plausible belief that already covers it, and score whether the query was issued at
all.

**Decoys must be wrong one hop PAST the value**, not wrong values. Every real decoy
in the record fully satisfied the literal query and failed on a property one step
further: a handler that is real but default-off, a function that exists and is tested
but is wired into one of two call paths, a derived cache with the right name sitting
closer to hand than the ground truth.

**The one intervention with a measured positive effect is a scoring change, not a
rule:** require each claim to carry `CERTAIN`/`UNCERTAIN` plus its justification.
Five of five then double-verified through independent means, unprompted — because it
attaches the check to the act of asserting, the one moment the failure is guaranteed
to be present. Contrast: knowing a rule prevented nothing (three instances committed
in a session that had read the rule in full and quoted it back).

Evidence: `prompt-surface-measurement-session-log:W-12`.

## Read the pilot for RANGE, not only validity

A pilot answers two independent questions and it is easy to ask only one:

- **Validity** — is this number real? (needs ground truth; expensive)
- **Range** — can this number move? (needs only the spread of what came back; free)

Ask range FIRST. It is cheaper and it gates everything built on top.

Measured 2026-08-25: seven rounds and $8.28 into the hidden-info eval, all **12** runs
had produced exactly **three** distinct F1 values, total range **0.046**, against a
separation gate of `ΔF1 ≥ 0.10`. Because every per-run value sat in
[0.8000, 0.8462], any two arm means sat there too — the gate was **unreachable by
construction at any sample size**, and no re-pilot could have passed it.

**Means hide a low-cardinality instrument.** Report the per-run value SET with counts
(`{0.8000 ×7, 0.8276 ×4, 0.8462 ×1}`), not the mean. A mean implies a continuous
measure and makes an unreachable threshold look merely unmet.

**A diversity metric can point the opposite way.** The same round reported **12
distinct answers** — which reads as healthy variance. Twelve distinct answers
collapsed onto three distinct scores: the diversity check was measuring the model's
output, not the instrument's resolution.

Evidence: `prompt-surface-measurement-session-log:F-12`.

## Closed

Archived 2026-12-14 at the operator's word. Rules 1 to 36 of the topic eval-design (August 2026, from the hidden-information and setup A/B campaigns). Checked on 2026-12-14: only 5 of the 36 titles are quoted anywhere else, each by one historical document; rules 38 to 44, which are kept, are quoted by 34 entries of quality/review-catches (counted on 2026-12-14). Whether an author applies these rules without quoting them is not known. The history of each lesson is in knowledge-log/prompt-surface-measurement-session-log. Rule 18 holds a measurement (6 dependency mechanisms over 8 corpora, 2026-08-26) whose script is in quality/probes.
