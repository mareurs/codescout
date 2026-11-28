---
id: '59ebeebb6ed05c89'
kind: research
status: reference
title: Prompt Hamsa — subtract-and-measure protocol
tags:
- prompt-hamsa
- prompt
- audit
---

# Prompt Hamsa — subtract-and-measure protocol

The rules for a change to a codescout prompt surface. They were the Protocol section of the tracker `prompt-hamsa-audit-log`, which moved into the box `prompt-hamsa` on 2026-11-25. Each audit is an entry of that box (`codescout box prompt-hamsa list --all`), and an entry titled `A-N: …` is the audit that the Protocol calls `A-N`. A new audit is a box entry, not a section here.

## Protocol — subtract-and-measure (P-1..P-8)

Binding for any change to a codescout prompt surface (the two `source.md` slices, `builders.rs`, guides, CLAUDE.md, companion hook text). Worked example: [[2026-11-25-a-14-anti-tidying-snippet-fable-tuning-ft-2-pre-registered-a:A-14]]; reusable template: `prompt-engineering/scenarios/fable-tidying/`. P-3's base-arm-first rule is also cross-repo craft as **prompt-hamsa Heuristic 12**. P-2a's observable table travels with the pre-registration rather than with this repo: it is mirrored at `claude-plugins:docs/templates/eval-pre-registration.md`.

- **P-1 — Name the failure first.** A prompt change needs a locally observed failure (field transcript, tracker entry) or an explicitly-flagged imported claim (migration guide, forum). An imported claim is a hypothesis to test, not evidence to act on ([[2026-11-25-a-14-anti-tidying-snippet-fable-tuning-ft-2-pre-registered-a:A-14]]).
- **P-2 — Pre-register before running.** File the A-N entry in the box `prompt-hamsa` (gap, move, prediction, confidence) **with a decision rule** — numeric ship/no-ship thresholds — before any arm runs. The entry stays `open` until evidence lands. A post-hoc threshold is a rationalization. **And fill the observable table below — it is a required field of the pre-registration, not a later check.**

  **P-2a — the observable table (required).** For each observable the decision rule reads, write down what it RETURNS in three worlds, before running anything:

  | trace | observable returns |
  |---|---|
  | treatment works | ? |
  | treatment fails | ? |
  | treatment absent (no treatment at all) | ? |

  **Stop rule: if two rows hold the same value, the observable is dead — fix it before running.** Most often the collision is *works* against *absent*, which is the signature of a failure signal defined as an ABSENCE: it reads the same when the treatment worked and when the treatment was never attended to at all, so the rule returns "holds" in both worlds and the eval measures nothing.

  This is P-6's three-way split as a form you have to fill in rather than a check you are supposed to perform.
- **P-3 — Base arm first; additions must prove the deficit.** Before measuring any snippet/instruction, run the no-change arm against a stimulus that tempts the failure. Base arm at ceiling → do NOT ship, skip the treatment arm ([[fable-tuning-findings:FND-9]]; [[2026-11-25-a-4-persona-as-authority-for-codescout-adherence-untestable:A-4]], [[2026-11-25-a-6-incentive-value-framing-for-adherence-is-untestable:A-6]], [[2026-11-25-a-8-codescout-persona-use-trackers-routing-run-2026-07-03:A-8]], [[2026-11-25-a-9-channel-provenance-does-not-confer-obedience-a-tracker:A-9]], [[2026-11-25-a-14-anti-tidying-snippet-fable-tuning-ft-2-pre-registered-a:A-14]]). Subtraction is the default direction; an addition ships only over a demonstrated deficit.
- **P-4 — Deletions carry the inverted burden.** For removals (the subtract half), the eval is that the cut does NOT regress what the text claimed to protect: regression scenarios or an observational window on real sessions (worked example: [[2026-11-25-a-2-codescout-claude-md-dead-tool-names-a-cross-surface:A-2]]).
- **P-5 — Mechanical checks over judges wherever the behavior is trace-observable** (tool calls, diff shape, file state). Judge rubrics only for genuinely semantic properties — one concept per rubric, tested on the realistic in-between response, response↔score bound (see `prompt-engineering/docs/integrations/claude-code-skills.md` § honest rubric).
- **P-6 — Mutation-test the checker before the arms.** Feed it a passing trace, a failing trace, and an absent-behavior trace; all three must split correctly (H9: mutate the output, not the prompt). An untested checker is a green bar, not an eval. **Pre-fill the split as P-2a's table rather than trusting yourself to run it** (the measured failure behind that: `claude-plugins:A-3`). Re-run all three traces against any observable you swap in; an already-collected baseline arm is the absent trace for every observable, not only the one it was designated for. **Do not respond to a recurrence by restating this rule again** — the failure mode is non-application of a present rule, and H10's finding is that the lever for that is a structural gate, never more text.
- **P-7 — Pin the generator model run-scoped** (`session.model` in `prompt_tdd.yaml`; restore after). Fable-targeted changes are measured on fable; ambient `/model` drift invalidates a call ([[2026-11-25-a-7-load-bearing-guidance-experiments-tests-1-2-footer:A-7]]).
- **P-8 — Ship only on the ship branch; fill the outcome either way.** The A-N entry gets its outcome the day evidence lands (`codescout box prompt-hamsa close <entry> held|partial|failed|unobserved --text reason -`) — ceilings and refutations are recorded with the same care as wins. A shipped change gets a follow-up measurement window before the entry closes.

**Baseline note (P-8a):** "original Fable captures" = the early-Fable JSONL corpus (~130 sessions, Jun 13–Jul 6, `~/.claude-sdd`) — a *stimulus source* (real transcripts → scenario fixtures), not an executable fixture. Executable baselines are prompt-tdd scenarios; `--compare` against `.prompt-tdd/baselines/` tags where regression tracking is needed.
