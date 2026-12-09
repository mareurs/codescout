---
kind: entry
status: done
title: I captured the mechanism in the wrong population, and refuted a hypothesis that was true
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-42 — I captured the mechanism in the wrong population, and refuted a hypothesis that was true

**Valid:** invariant

**Observed:** 2026-08-27. Having written [[knowledge-log-prompt-surface-measurement-session-log:W-26]] that morning — *capture the mechanism, don't
run another comparison* — I did exactly that, and reached a confidently wrong conclusion
anyway.

**What I did.** An open issue said harness runs log empty reasoning text, and named a
hypothesis: the client sets `thinking.display` explicitly, so the proxy correctly declines
to override it. I built a recording shim, captured the actual request bodies, and found
`{"type": "adaptive"}` with **no** `display`. I declared the hypothesis dead, moved the
issue to `zombie`, and told the user the symptom no longer reproduced.

**What was wrong.** All six captures were **manual `claude -p` runs under a rich profile**.
The issue is about **harness runs under a generated, empty profile**. Capturing the harness
directly, hours later:

    ~/.claude-sdd (rich)                      {"type":"adaptive"}                     212-345 chars
    ~/.prompt-tdd/profiles/... ({} settings)  {"type":"adaptive","display":"omitted"}   0 chars

Same prompt, same flags, same model, same tool count; only `CLAUDE_CONFIG_DIR` differs. The
original hypothesis was **right**, and I refuted it with evidence that was accurate about
something else.

**The refinement to [[knowledge-log-prompt-surface-measurement-session-log:W-26]].** Capturing the mechanism beats comparing outcomes — that still
holds, and it is what finally settled this. But a mechanism capture inherits the sampling
problem whole: **it names the axis only for the population you sampled.** I sampled the
population that was convenient to run, not the one the claim was about, and nothing in the
result flagged the substitution. A comparison at least *looks* like it needs a control
group; a mechanism capture looks self-evidently authoritative, which is exactly what makes
this failure quieter than [[knowledge-log-prompt-surface-measurement-session-log:F-38]]'s.

**Compounding error.** The first framing of that issue — "harness vs manual probe" — was
true all along. It had been rejected because its *evidence* was a contaminated selection
([[knowledge-log-prompt-surface-measurement-session-log:F-38]]). I then treated an unsupported claim as a refuted one and spent a second pass
proving the opposite of the truth. Unsupported and false are different things, and
conflating them cost the whole middle of the investigation.

**Severity:** high — a true hypothesis was closed, an issue was mis-statused `zombie`, and
a wrong conclusion reached the user twice (once as "the axis is dead", once as "the symptom
is gone"). Self-caught only because a paid re-run happened to look at thinking text again.

**Fix:** issue reopened `open` with the confirmed mechanism (`llm-proxy:20f6bfd`); the
"falsified" section is retained and relabelled as a record of a wrong refutation, since
deleting it would hide the shape. `eval-design` memory updated with the population rule.

**Status:** fixed-verified — mechanism confirmed by direct capture of the harness's own
requests, trigger isolated to the profile by a one-variable test.

**Index row:** | F-42 | I captured the mechanism in the wrong population and refuted a hypothesis that was true | fixed-verified |
