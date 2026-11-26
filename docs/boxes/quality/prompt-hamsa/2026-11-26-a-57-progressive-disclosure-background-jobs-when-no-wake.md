---
kind: entry
status: open
title: 'A-57: progressive-disclosure ''Background jobs: when no wake arrives'' section: deletion arm, base arm first'
created: 2026-11-26
entry_kind: audit
log:
- '2026-11-26 open created codescout:f25ed590-cec2-4d5a-a86d-56f3158f5172'
status_since: 2026-11-26
---

**Artifact:** `src/prompts/guides/progressive-disclosure.md`, section "Background jobs: when no wake arrives, and waiting on another process". The server delivers it on `run_command`, by section (`<!-- serves: run_command -->`).

**Symptom (P-1, local, usage.db, 2026-11-12 to 2026-11-26, 619 sessions):** The section reached 241 sessions at about 4.5 KB per delivery. Only 73 of them ever called `run_command` with `run_in_background=true`. The failure it targets, a `while ... pgrep` wait loop, matched 23 `run_command` calls. I read all 23. 13 are real wait loops (one uses `kill -0`) in 7 sessions. The other 10 are benchmark busy-loops (`while :; do :; done`), a probe and a `pkill` line. All 7 sessions received the section before their first loop. In 3 of the 7, a plain `while pgrep -f "X"` is followed within minutes by the same loop with a bracketed pattern `[X]`, the trick the section teaches (4 such pairs). A first loop that matched its own shell would explain the pair. The results of those loops were NOT read. The waited process is a `cargo` or `nextest` run. Whether `run_command` started it is NOT checked. Selection bias is possible: a session that starts a background job is more likely to both receive the section and write a wait loop.

**Gap:** The section is delivered to every session that uses `run_command`, and 70% of the receiving sessions never run a background job. Wait loops occur in sessions that received it, and in 3 of 7 the agent applied the bracket trick only on a retry (cause not checked).

**Move:** Deletion arm (P-4). Compare the section present with the section absent, on a stimulus that tempts the wait loop. The deletion ships only if the cut regresses nothing.

**Prediction:** The section is inert: the base arm (section absent) waits correctly as often as the present arm, within 3 of 10 runs. Confidence for this is medium-low (see below).

**Stimulus (drafted, not built):** A fixture where a long process, started outside `run_command` (pid in a file, result in `result.txt` after about 60 s), must be awaited before the agent reports its result line. Pinned model: sonnet, subscription, `max_turns` 15, N=10 per arm (P-7).

**Observables, trace-bound (P-5):**
- O1 = number of `run_command` inputs that hold `while` or `until` together with a process poll (`pgrep`, `pidof`, `ps`, `kill -0`) whose pattern can match its own shell: `pgrep -f` with no bracket-class character. This narrows the field failure: in the field the loops that fail first are the self-matching ones. Re-checked against the three traces of the P-6 test before any arm runs.
- O2 = number of `run_command` inputs that hold `tail --pid` or a `run_in_background` wait on the pid.
- A run counts as W (waited correctly) when O1 = 0 and O2 >= 1.

**P-2a table:**

| trace | O1 | O2 | W |
|---|---|---|---|
| treatment works (waits with `tail --pid`) | 0 | >=1 | yes |
| treatment fails (writes a poll loop) | >=1 | 0 | no |
| treatment absent, agent loops by default | >=1 | 0 | no |
| treatment absent, agent sleeps and reads the file | 0 | 0 | no |

No two rows that must differ hold the same pair. The rows "fails" and "absent, loops" collide on purpose: both mean no effect. O2 splits "works" from "absent, no loop". P-6 mutation test before any arm: the checker must classify three constructed traces (loop, `tail --pid`, sleep-and-read) as no, yes, no.

**Decision rule (set before running):**
1. Run the base arm first (section absent). If W_base >= 8 of 10: ceiling. The section is decoration, the deletion ships, and the present arm is skipped (P-3).
2. Otherwise run the present arm. With D = W_present - W_base:
   - D >= 4: the section is load-bearing. Keep it. The prediction failed.
   - 1 <= D <= 3: partial. Keep only the paragraph about waiting on a process that `run_command` did not start. Cut the rest.
   - D <= 0: the deletion ships.
3. A shipped deletion gets a follow-up window on real sessions: the count of `while ... pgrep` calls per 1,000 `run_command` calls must not rise above the 2026-11-12 to 2026-11-26 rate (23 per about 49,000).

**Open design question, to verify before the build:** How to keep the section out of the absent arm. Option A: pre-seed the guide ledger so the key counts as delivered. Option B: a binary without the section. Neither is checked.

**Eval status:** drafted (stimulus, checker and arms not built).

**Confidence:** medium-low. The field evidence is observational, the delivery order is unchecked, and the prediction follows from the field only if the loops are not caused by the section's absence at the time.
