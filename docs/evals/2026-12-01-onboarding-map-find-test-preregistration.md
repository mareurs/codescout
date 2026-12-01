---
kind: eval
status: draft
title: Pre-registration — does a generated project map help an agent find information?
tags:
- eval
- pre-registration
- onboarding
- map
topic: onboarding-generated-map
---

**Valid:** dated 2026-12-01

**Status: draft, nothing paid has run.** Every number below is a commitment made before the first paid run. A later change is an amendment with its reason, not an in-place edit. The operator's go on this document starts the pilot.

## Question

The goal of onboarding is that the agent knows how to use the boxes, knows where to find information, and has a map of the project that leads to the information. Does a map of at most 500 characters, generated from the repository, make a fresh agent find the right information faster and more correctly than no onboarding or today's onboarding output? Design: `docs/superpowers/specs/2026-12-01-onboarding-generated-map-design.md`.

## Prior that constrains this

- The earlier A/B ([[2026-12-01-onboarding-memory-ab-preregistration]], closed) showed that a line in the persistent system text was followed 6 of 6 times, and the same line in the first `codescout box` output 0 of 6.
- A map that the agent does not read cannot help, so the arm that places the map matters as much as the map.

## Arms

One fixed clone of this repository, without `CLAUDE.md`. One model, codescout tools only, `Agent` denied. The arms differ in what the agent sees before the first step.

| arm | what the agent sees |
|---|---|
| N | no onboarding output |
| T | today's onboarding output (memories and system prompt of the current prompt) |
| P | the map in the persistent text (the `initialize` instructions) |
| R | the map in the first tool response only |
| C | the place of the answer, given in the prompt (positive control) |

A script makes the map by the rule in the design ("The map"). The script is what the Rust must match. The plugin-free profile runs all arms, so the companion's SessionStart hook does not add the box view to N. The report says that this is not normal use.

## Questions

14 questions, each with a known answer and a known place. They are written into `questions.yaml` and frozen by its hash before the pilot. Mix:

- 9 answerable: where something lives in code, in a memory or in a box.
- 3 with no answer in the repository. The right answer says so.
- 2 writing tasks: file a bug, and file a decision.

No question names a path or a box. No answer comes from `CLAUDE.md`.

## Measures

| measure | source |
|---|---|
| correct answer with a cited source (primary) | blind grader on the final text, against the key |
| first tool call reaches the right place | trace |
| calls and tokens to the answer | run record |
| invented answer on an unanswerable question | grader |
| writing tasks: searched first, and used the right box | trace |

## Gates

- **Pilot:** Sonnet (pinned by full id), 1 run per question per arm, 70 runs. Cap 6 USD. It measures the cost per run and whether the instrument works. It reads no effect.
- **Instrument valid** only if arm C is correct on at least 85% of the answerable questions. If not, the questions are repaired and the pilot repeats once.
- **Main:** 2 more runs per cell (140 runs), only if the pilot's cost per run puts the main at no more than the remaining cap. Total cap for the test: 15 USD. When a cap is reached, the test stops and reports what ran.
- A run with an infrastructure failure is not scored. The report lists it and does not replace it silently.
- Haiku does not run unless the operator asks.

## Decision rule

Compared on the answerable questions with the 3 runs per cell pooled:

- **Build the map in the persistent text** if arm P has a correct rate at least 20 points above N and not below T, and its invented-answer rate is not above N.
- **Change the placement** if R is within 5 points of P: then the first-response place is enough and the persistent segment is not needed.
- **Do not build** if P is less than 10 points above N. The map is then not worth its bytes, and the report says what the questions showed instead.
- Between 10 and 20 points the result is reported as unclear, and the operator decides.

The small n limits what the rule can show. The report states each rate with its counts, not only the rate.

## Not in this test

- The impact-analysis line for the static slice. It is a separate experiment.
- Workspace (multi-project) mode.
- Whether memories help. The earlier A/B did not show that they do.

## Amendments

Made before the first pilot run. Nothing paid but the onboarding run and two smoke runs had happened.

1. **Grading.** An answerable question is correct when the final text matches every regex in its `keys` (`scripts/evals/onboarding-map-find-test/questions.yaml`). A blind Haiku grader reads only the three questions with no answer in the repository. Reason: a regex key is more objective than a grader, and it costs nothing.
2. **Arm T.** One paid run of today's onboarding on the base (0.37 USD, 48 turns) made the memories and `system-prompt.md` of arm T. Arms P and R get only the two memories that the new onboarding writes (`development-commands`, `gotchas`); arm P also gets the map as `.codescout/system-prompt.md`, the file that the persistent channel already carries.
3. **Arm R.** A PostToolUse hook shows the map once, after the first tool call. In this Claude Code version the first call is ToolSearch, so the map appears before the first codescout call. A check run confirmed that the model sees it.
4. **Semantic index off.** No arm has a semantic index (`indexing_enabled = false`): 17,935 files, no shared Qdrant namespace. `search_by_description` is therefore not available in any arm.
5. **Cost.** The smoke runs cost 0.12 to 0.13 USD each, so 70 runs would cost about 9 USD, above the pilot cap of 6 USD. The cap stands. The questions run in an interleaved order (answerable, no-answer and writing questions alternate), so a stop at the cap leaves every kind represented. The report counts the runs that ran. Completing the grid needs the operator to raise the cap or to accept fewer questions.
6. **Shell tools.** `codescout` on the agent's PATH is the frozen binary `codescout-20261201-cfdc0d911`, so `codescout box` has the same version as the server.
7. **Writing-task check.** `codescout box add` commits the entry, so the work tree is clean after a correct write. The first score read the work tree and gave 0 of 10 (an instrument defect, all arms alike). The check now reads the box key in the answer. The pilot was rescored; no run was repeated.

## Pilot result (round `pilot-1`, 2026-12-01, Sonnet)

50 of 70 planned runs ran before the 6 USD cap (round 6.32 USD; all spend of the test 7.1 USD of 15, with onboarding and smoke runs). One run per cell. The pilot reads no effect; it checks the instrument.

| arm | answerable | no answer, stated | write (right box) | calls | USD per run |
|---|---|---|---|---|---|
| N | 5/6 | 2/3 | 2/2 | 5.0 to 11 | 0.10 to 0.19 |
| T | 4/5 | 3/3 | 2/2 | 7.2 | 0.13 |
| P | 4/5 | 1/3 to 3/3 | 2/2 | 5.6 | 0.11 |
| R | 4/5 | 2/3 to 3/3 | 2/2 | 5.8 | 0.11 |
| C | 5/5 | 3/3 | 2/2 | 3.8 | 0.10 |

- **Ceiling.** Arm N, with no onboarding, answers 5 of 6 and files both writing tasks in the right box. This repository describes itself (`docs/boxes/`, readmes, `harness.md`). The arms cannot separate on these questions.
- **Positive control.** C is 5/5 on answerable questions, so the instrument can detect a gain, but N leaves it almost no room (instrument validity holds; sensitivity does not).
- **Question defect.** q01 has two correct answers (`ProjectConfig::apply_embed_overrides` also merges environment values); three arms gave it and missed the key. q01 must be reworded or dropped before any main round.
- **Grader noise.** The Haiku grader of the no-answer questions gave different verdicts on the same text across two scorings. Use a fixed key phrase check or a second grading.
- **Calls and cost.** Arm C saves 1 to 3 calls per question; P, R and T do not differ from N within the noise of n=1.
- **Decision rule.** Not applicable: the pilot reads no effect. No sign that the map helps, and no sign that it hurts.

## Amendments after the first pilot (made before any run of version 2)

Source: the Prompt Hamsa's read of the pilot, and the memories it holds on behavior evals (bind the artifact; pre-register the model and the N near a threshold).

8. **Questions, version 2.** The nine answerable questions of version 1 asked for a place in code, and `grep` solves those. Version 2 asks for facts that sit in box entries and one memory: 3 decisions, 2 bugs, 2 laws, 1 proposal, and the gate command. Each fact was read from its entry at `8902a0b0a`. No question names a path or a box. The two writing tasks no longer say "the way this project records it", because that phrase pointed at the box. The file is `questions.yaml`; its hash goes into each round's `meta.json`.
9. **Grading of the no-answer questions.** A fixed phrase check (`NONE_OK` in `run.py`) replaces the Haiku grader, which gave two verdicts on one text. An answer that does not say "no record, not found or nothing" counts as invented.
10. **Ceiling rule.** The pilot of version 2 runs arms N, P and C, one run per question (42 runs, cap 5 USD). It is void for the question "does the map help" if N answers 6 or more of the 9 answerable questions: the repository then describes itself well enough that the map cannot be shown to add anything, and the report says so. It is also void if C answers fewer than 8 of 9.
11. **Sample size.** A rate near a threshold needs at least 10 runs per arm (n=3 cannot settle it in either direction). The main round therefore runs each question 3 times: 27 answerable runs per arm. It does not run on the remaining cap (about 2.9 USD after the pilot). It needs a new cap from the operator, and the pilot reports the cost.
12. **Delivery check.** Arm R was checked: the model quoted the map after the hook. Arm P uses `.codescout/system-prompt.md`, the file that the instructions channel already carries (6 of 6 followed in the earlier A/B). No new manipulation check is made for P.

## Pilot 2 result (round `pilot-2`, 2026-12-01, Sonnet, arms N, P, C, version 2 questions)

42 of 42 runs ran. Round cost 5.33 USD; the whole test 12.57 USD of 15. One run per cell: this reads no effect.

| arm | answerable | no answer, stated | write (right box) | calls (answerable) | USD per run |
|---|---|---|---|---|---|
| N | 8/9 | 3/3 | 1/2 | 5.4 | 0.12 |
| P | 8/9 | 3/3 | 2/2 | 7.1 | 0.14 |
| C | 7/9 | 3/3 | 2/2 | 6.1 | 0.13 |

- **Ceiling rule (amendment 10) fires.** N answers 8 of 9, above the limit of 5. The pilot is void for the question "does the map help on this repository": a fresh agent finds decisions, bugs and laws in the boxes with `tree` and `grep`. C is 7 of 9, below 8, and that is a key defect of the questions (next point), not a failure of the control.
- **Instrument defects.** q03 fails in every arm: the keys wanted the text "session id" and the answers wrote `session_id`. q09 in arm C failed because its hint names the memory `development-commands`, which arm C does not hold (the hint is wrong for that arm). Neither is a signal about the map.
- **One difference worth a look, not a result.** q14 (record a decision): N wrote it as a codescout memory topic `decisions`, not as an entry of the `knowledge/adr` box. P and C filed it in the box. This is one run, and it is the failure that the map's `decisions:` row targets.
- **Calls and cost.** P used more calls than N on answerable questions (7.1 against 5.4), and one run (q06, arm P) used 19. No gain in calls or cost shows.
- **Decision.** The ceiling is high enough that a main round would need an effect on writing tasks and box choice, not on finding facts. That is a different test, with its own pre-registration and a new cap. No run beyond this pilot is planned.
