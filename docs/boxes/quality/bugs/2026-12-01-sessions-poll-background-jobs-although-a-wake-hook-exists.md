---
kind: entry
status: mitigated
title: sessions poll background jobs although a wake hook exists, and the effect of the promotion is unmeasured
closed: 2026-12-19
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 investigating created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-19 investigating -> mitigated codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-19
---

## Summary

A background job started with `run_command(run_in_background=true)` is ended by a companion hook that wakes the idle session. Sessions often read the job, sleep, or schedule a wake instead of ending the turn. On 2026-11-10 the spawn hint, the activation guide and the subagent reminder were changed to promote the wake. Whether that changed behavior has not been measured. This bug stays open until the measurement is repeated.

## Symptom (Effect)

Last 7 days before 2026-11-10, four profiles, paired by `@bg_` handle: main sessions 523 starts, 440 woken (84%), 375 clean flow (72%), 87 early reads before the wake (47 within 3 calls of the start). Subagents 101 starts and 0 wakes by design, 58 reads and 88 sleeps. `Monitor` calls 0; `ScheduleWakeup` 95.

## Reproduction

Not a defect with a repro. It is a rate. The mining scripts and the baseline are in codescout memory `research/wake-hook-promotion-20261110`.

## Environment

Claude Code 2.1.319 to 2.1.322, codescout-companion hook `wake-on-job-end.mjs` (Claude Code only), codescout `experiments`.

## Root cause

Established: the spawn hint told the model to read the job and never said a wake follows, and the wake recipe sat in a guide that most sessions fetched late. Not established: whether that explains the early reads. Some are legitimate progress checks, and 83 main-session starts got no wake for a reason that was not found.

## Evidence

- Baseline and method: memory `research/wake-hook-promotion-20261110`.
- Fix commits: codescout `22cc87a0f` (hint and bootstrap bullet), claude-plugins `c607dcd` (subagent rule). Memory commit `740ea56bb`.

## Hypotheses tried

- The Monitor rule in the profile `CLAUDE.md` files competes with the wake: refuted for behavior, because no session called `Monitor`. The rule is rewritten anyway.

## Fix

Shipped 2026-11-10, effect unmeasured: the start hint says to end the turn when the hook is active; one Phase 0 bullet in `project-activation-bootstrap`; one line in the subagent reminder; the four profile `CLAUDE.md` rules name the wake.

## Tests added

None for the behavior change. The cold-emission ceiling test and the tool-surface tests pass with the new text. N/A for the measurement: it is a transcript count, not a test.

## Workarounds

None needed.

## Resume

On or after 2026-11-17, re-run the two scripts in the memory with `cut` set to a fixed epoch after the rebuild (about 2026-11-10 11:30 local). Compare like with like against the baseline. Close as `fixed` if clean wake flow is well above 72% and early reads within 3 calls are well below 47, on at least 200 paired main-session starts. If the result is flat, try a spawn-time line from the companion hook itself; it is true without the "if the hook is active" condition. Check first whether `wake-on-job-end.mjs` can emit context at spawn. Peer sessions on the old binary dilute the window until they run `/mcp` or restart.

## References

- Memory `research/wake-hook-promotion-20261110`.
- `src/tools/run_command/inner.rs` (`spawn_background_command`), `src/prompts/guides/project-activation-bootstrap.md`, `src/prompts/guides/progressive-disclosure.md` § Background jobs.
- `claude-plugins/codescout-companion/hooks/wake-on-job-end.mjs`, `claude-plugins/codescout-companion/hooks/subagent-guidance.mjs`.

## Measurement 2026-12-20 — the close rule is met

I repeated the measurement with the two mining scripts of `promoting-the-background-job-wake-hook-and-how-to-measure-it` (knowledge/reference), the same scripts as the baseline. The only edits: `cut` is a fixed epoch, and a file that vanishes between `glob` and `getmtime` is skipped. Three profiles were read: `.claude`, `.claude-kat` and `.claude-stef` (`.claude-sdd` holds no transcript of this project).

| Main sessions | Baseline (7 d before 2026-11-10) | Window A (files modified since 2026-11-10 11:30) | Window B (files modified since 2026-12-06) |
|---|---|---|---|
| Paired starts | 523 | 3155 | 1089 |
| Woken by the hook | 84.1% | 93.6% | 92.9% |
| Clean flow (wake, no read or sleep first) | 71.7% | 87.4% | 85.8% |
| Read the job before the wake | 14.9% | 8.0% | 7.4% |
| Sleep, `tail --pid`, `Monitor` or `ScheduleWakeup` while open | 17.2% | 5.7% | 8.5% |
| First read within 3 calls of the start | 47 = 9.0% | 168 = 5.3% (28 per 523 starts) | 52 = 4.8% (25 per 523 starts) |
| Median seconds to the first read | 88 | 51 | 39 |
| Starts with no wake | 83 = 15.9% | 203 = 6.4% | 77 = 7.1% |

The rule of this entry was: clean flow well above 72% and first reads within 3 calls well below 47, on at least 200 paired main-session starts. Both windows meet it, with 3155 and 1089 starts. Per 523 starts, the early reads fell from 47 to 28 and 25.

What the measurement does not show:
- **No attribution.** A window is not a controlled trial. The task mix, the hook text of the companion and the sessions of the window all changed in six weeks. Window B has less pre-change data in it than window A, and it gives the same result.
- **The effect is a floor.** Sessions on the old binary keep the old hint until `/mcp` or a restart, and they sit inside both windows. That dilutes the effect and does not inflate it.
- **Subagents did not change.** They have no wake by design. Window A: 154 starts, 60% read the job (baseline 57%), 92% slept or scheduled (baseline 87%). Window B holds only 8 subagent starts.
- **The no-wake cause is still unknown.** Almost every no-wake start of main sessions is in a file that got other wakes (202 of 203 in A, 77 of 77 in B). I did not look for the cause.
- **Polling is lower, not gone.** About 7% of main-session starts are still read before the wake.

I closed the entry as `mitigated`, not `fixed`, for these reasons: the polling rate fell and did not reach zero, no test guards the behaviour, and the cause of the no-wake starts is open.

## Measurement 2026-12-28 — the close rule is not met for Dec 21..26

Method, tables and limits: `docs/evals/2026-12-28-bl-89-wake-flow.md`. Main sessions, paired starts, days in Europe/Bucharest.

| | Dec 14..19 | Dec 21..26 |
|---|---|---|
| Paired starts | 727 | 208 |
| Clean flow, original measure | 89.3% | 61.1% |
| First read within 3 calls, per 523 starts | 22.3 | 52.8 |
| Clean flow, all wakes counted | 92.7% | 69.2% |
| No wake, original measure | 7.2% | 21.6% |
| No wake, all wakes counted | 2.1% | 0.5% |

- **Most starts "with no wake" had one.** A wake that reaches a working agent is stored as a `queued_command` attachment, which the old scripts do not read: 37 of 52 and 44 of 45. This corrects "the no-wake cause is still unknown" above for these windows. The older windows were not read again.
- **Polling rose again in the second window.** The cause is not known, and 13 sessions are too few to call it worse than the November baseline.
- The status stays `mitigated`. The open work is the queue entry BL-89.

## Closed

Re-measured 2026-12-20 with the baseline scripts: clean flow 71.7% to 87.4% (3155 starts) and 85.8% (1089 starts); first reads within 3 calls 47 to 28 and 25 per 523 starts. The close rule of this entry is met. Mitigated, not fixed: about 7% of starts are still read before the wake, no test guards it, the no-wake cause is open. See the Measurement section.
