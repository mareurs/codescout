---
kind: entry
status: done
title: Running the second baseline the spec asked for overturned the headline it was meant to confirm
closed: 2026-08-26
created: 2026-08-26
entry_kind: win
status_since: 2026-08-26
archived: 2026-12-01
---

## W-20 — Running the second baseline the spec asked for overturned the headline it was meant to confirm

**Valid:** dated 2026-08-26

**Observed:** 2026-08-27, blast-radius. The spec said *"baseline with Sonnet and Opus."* The
2026-08-26 pilot ran ten Sonnet runs and produced a clean, gated, fully-caveated result — and
the Opus arms were nearly dropped as a nice-to-have, because the Sonnet result already looked
finished.

**Pattern:** when a spec names two conditions and the first one produces a publishable answer,
**run the second anyway** — the risk is not that it adds nothing, it is that the first answer
silently over-generalised.

**Counterfactual, and it is not hypothetical.** The published headline was *"handed a narrow bug
report, the agent does not go looking for who else depends on the code — and no toolset changes
that."* Four Opus runs at **$2.26** showed that is a **Sonnet** fact and false of Opus, which
reaches 8-10 of 11 unprompted, beating Sonnet's *hinted* ceiling. Worse for the original claim:
the tool advantage that carried the entire Sonnet result — 4/4 against 0/4 on the rename-chase
bucket — **disappears** on Opus, where the plain shell reaches it too.

So the scope error was in the load-bearing sentence, and it was the kind that reads as a general
truth about agents while resting on one model tier. Nothing in the Sonnet data hinted at it: all
five arms scored, no gate refused, every caveat pre-registered.

**What made it cheap enough to be worth doing:** the arm was a config change, not a new fixture.
`gen.py` gained a per-dir `model` with a sonnet default, and the five existing configs
regenerated **byte-identically** — verified, because that is the check that the already-scored
runs were not disturbed. A model dimension that costs one dict key and $2 is not a nice-to-have.

**Two guards worth copying, both added with the arm rather than after:**

- `test_the_opus_arms_differ_from_their_sonnet_twins_ONLY_in_model` compares the *pair* —
  deny-list, profile, prompt and runs must match, model must not. Every other test in that file
  pins one field against a table in isolation, so nothing else compared the twins to **each
  other**, and adding a row to two tables is exactly how a confound would have entered.
- Model is pinned by value on **every** dir, not just the new ones, so an arm that silently
  drifted to a different model fails loudly instead of becoming a confound wearing the clothes
  of a tool condition.

**Confirming data points:** this one. The nearest relative is [[knowledge-log-prompt-surface-measurement-session-log:W-19]] (staging caught defects
*before* the headline); this is the mirror — a second condition caught a defect *in* a headline
already published.

**Impact:** high — the difference between publishing a fact about agents and a fact about one
model, at $2.26 and one config key.

**Promote-when:** a second work stream finds that an unrun condition from its own spec changes a
published conclusion. At two datapoints, promote to `eval-design` as: *"A spec's unrun condition
is a live threat to the conclusion you already drew — run it before publishing, not after."*

**Status:** validated — single datapoint, but the overturned claim was the document's headline
and the correction is committed.

**Index row:** | W-20 | Running the second baseline the spec asked for overturned the headline it was meant to confirm | validated |
