---
kind: entry
status: dropped
title: Eval design rules 35-36 of 44 (archived)
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Moved from the topic `eval-design` on 2026-12-14.** Archived on the same day.

## Match results by an identifier the runs carry — never by searching for content

Measured 2026-08-27, the hard way. To find which of my probe runs produced a signal, I
queried a shared observability log and selected the relevant traces by **searching each
trace body for the prompt string**. The resulting table showed a clean, large,
expected-direction effect between two conditions. It was fabricated.

**The prompt string was in my own session's traces, because I had typed it into the
shell commands that launched the probes.** Running the experiment put the experiment's
marker into the observer's own record; a content match then swept both in and credited
all of it to the subject. Re-attributing by `session_id` showed every positive belonged
to my session and every actual probe was negative.

**When you search a shared log for evidence of your experiment, you are in that log
too.** Anything that logs your activity alongside the run's — a session transcript, a
proxy, an APM, a CI log, a shared database — has this property.

Why it is dangerous rather than merely wrong: it fails with **no error, no sparseness,
and no noise**. It yields a clean table with a large effect in the direction you
predicted, which reads as strong evidence. Mine was half true — the negative rows were
genuine — and half-true tables are the convincing kind.

**The remedy is two rules, both cheap:**

- **Capture an identifier from each run's own output** (`session_id`, request id, run
  id) and match on that. If a run does not emit one, make it emit one before measuring.
- **Vary exactly one input per comparison**, and hold the rest byte-identical. The A/B
  that settled this differed only in one CLI flag; everything else — profile, model,
  permission mode, deny-list, cwd — was the same string.

**And replicate before publishing a between-condition claim**, especially after any
earlier claim in the same session turned out wrong. Two prompts, same result, is cheap
insurance against a third retraction.

**Corollary — a striking figure that cannot discriminate is not evidence.** A sibling
entry the same day rested on "95% of billed output tokens were never returned", which is
equally consistent with *the model omitted it* and *our own request asked it to*. A
measurement that cannot separate the hypotheses cannot choose between them, however
dramatic it looks.

## When you have an axis but no mechanism, capture the mechanism first

An investigation that compares outcomes produces an **axis**: "runs of type A came
out different from runs of type B." The axis names a knob, and the knob is supplied
by *you* — from whatever varied most visibly between the groups you happened to
select. The data never names it. This is why a wrong axis feels earned: it arrives
attached to a real difference.

Measured 2026-08-27 on the empty-thinking investigation. The axis was wrong twice:

    round 1  "harness runs vs manual probes"    wrong -- selection never validated (F-38)
    round 2  "--output-format json vs stream-json"  wrong -- refuted by request capture

Round 2 was filed with a controlled A/B, session-id matching, two prompts, both
replicates consistent — every methodological box round 1 had missed. It was still
wrong, because a better comparison is still a comparison.

What settled it was ~90 lines of recording proxy, run once: capture the actual
request bodies. Both arms send `thinking: {"type": "adaptive"}` with no `display`
and `stream: true`. That single observation killed the hypothesis (the client never
sets `display`) *and* the axis (`--output-format` never reaches the wire) — two
claims, no statistics, no n.

**The test:** before designing another comparison, ask *"can I observe the mechanism
directly, and what would it cost?"* If the answer is "an afternoon", the comparison
is the expensive option, not the cheap one. Comparisons are cheap to *run* and
expensive to *interpret*; a mechanism capture inverts that.

**What the wrong axis was about to buy.** The issue's preferred fix was a config flag
forcing `display: "summarized"` even when a client set it explicitly — a behaviour
change to a shared observability proxy that would have overridden nothing, shipped
green, and left a permanent flag documenting a client behaviour that does not exist.

**Corollary — capture the mechanism and the effect may go too.** The same six runs
that killed the axis also failed to reproduce the *symptom*: json and stream-json
both logged 212–345 chars of thinking, across shim/no-shim and sonnet/opus. Check
before assuming the phenomenon is still there; an issue can be stale in the effect
as well as in the cause. Rule out "a fix landed in between" by the clock, not by
plausibility — here the running binary predated both fixes, so it was not available
as an explanation and the residue had to be named honestly instead.

Pairs with `prompt-surface-measurement-session-log:W-26` and
`…:F-38`, and with "Match results by an identifier the runs carry".

### …and capture it in the population the claim is about

Amended the same day, by the rule failing. Having written the above, I captured request
bodies to test "the harness logs empty reasoning text", found the hypothesised cause
absent, and closed a hypothesis that was **true**. All six captures were manual `claude -p`
runs under a rich profile; the claim was about harness runs under a generated, empty one.
Same prompt, same flags, same model — only `CLAUDE_CONFIG_DIR` differed:

    rich profile    {"type":"adaptive"}                       212-345 chars of thinking
    empty profile   {"type":"adaptive","display":"omitted"}   0 chars

**A mechanism capture inherits the sampling problem whole.** It names the axis only for the
population you sampled, and it is *quieter* than a bad comparison: a comparison visibly
wants a control group, while a capture of "what the client actually sent" reads as
self-evidently authoritative. So the question is two questions, not one — *can I observe the
mechanism directly?* and *am I observing it in the thing the claim is about?* The second is
the one that gets skipped, because the convenient population is usually the one you can run
in a scratch directory.

**Corollary, which cost the middle of that investigation:** "the evidence for X was
contaminated" does not mean "X is false". The first framing there was rejected for a bad
selection (F-38) and I then treated it as refuted rather than unsupported — and spent a
whole pass proving the opposite of the truth. Unsupported and false need different next
actions: one wants better evidence, the other wants a new hypothesis.

## Closed

Archived 2026-12-14 at the operator's word. Rules 1 to 36 of the topic eval-design (August 2026, from the hidden-information and setup A/B campaigns). Checked on 2026-12-14: only 5 of the 36 titles are quoted anywhere else, each by one historical document; rules 38 to 44, which are kept, are quoted by 34 entries of quality/review-catches (counted on 2026-12-14). Whether an author applies these rules without quoting them is not known. The history of each lesson is in knowledge-log/prompt-surface-measurement-session-log. Rule 18 holds a measurement (6 dependency mechanisms over 8 corpora, 2026-08-26) whose script is in quality/probes.
