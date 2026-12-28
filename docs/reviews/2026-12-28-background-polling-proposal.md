# Proposal: an answer at the poll for a main agent that waits on its own background job

**Status:** draft for the operator. It changes no ADR, guide, tracker or code. One point is agreed: on 2026-12-28 the operator chose to raise the watcher limit from 30 to 120 minutes (section 6a), as a separate task. The rest is not decided.
**Date:** 2026-12-28 · **Base:** codescout `b69f6cf70`, claude-plugins `5cba457c`
**Question:** when the main agent waits in a foreground `run_command` on a background job that it started itself, should the answer say "you can end the turn, a wake is armed"?

**Words used here.** A *handle* is the `@bg_…` name of a background job. A *poll* is a foreground call that sleeps and names a handle. The *watcher* is the companion hook process that waits for the job and wakes the session. *Armed* means that a watcher is running. The *background-start section* is the guide text "Background jobs: start, end the turn, read after the wake".

## Summary for the operator

**Recommendation: keep the current guidance now. Do not re-serve the background-start section, and do not ship an answer at the poll yet. Raise the watcher limit from 30 to 120 minutes first (agreed, section 6a). If polling is still worth fixing after that, the next step is a silent measurement in the companion.**

1. **The polling is real, but uneven.** The recorded limit is 5 polls per 100 background starts. The pooled rate is 9.7. This repository's journal gives 2.9; the second journal gives 12.5. All 115 counted polls are recorded as main-agent calls, in 34 sessions, with at most 20 in one.
2. **Crossing the limit does not prove the recorded remedy.** The bug that set the limit also compared the remedy: 0.5 polls per 100 starts without the section, 0.8 with it. That comparison was not randomised, and polling was near zero then. It shows no benefit, and it cannot rule one out at today's rate.
3. **"Armed" can be observed. "Will be delivered" cannot.** `claude -p` gets no wake, and 6 to 7% of main-session starts had none for an unknown reason (measured 2026-12-20). In November, 43 of 56 jobs of 30 minutes or longer lost their end wake; in this week's records none did.
4. **The reach is limited.** Only 28% of the main agent's own-job waits name a handle (105 of 374). A line that arrives after the poll cannot save the first wait.
5. **If something is built later,** the best form is one line from the companion's Claude Code mod, after the poll. A refusal is the worst.

**The operator is asked to decide:**

- (a) Keep, as above?
- (b) Replace the remedy clause of the re-check rule, as worded in section 6?
- (c) Which record holds: A-57 (operator, 2026-11-26: keep delivering the guide section on what to do when no wake arrives), or A-62 (2026-11-28: removed that delivery)?
- (d) Allow the silent measurement of section 7, step 2? It needs a small companion change.

## 1. What exists today

| Surface | What it says or does | Source |
|---|---|---|
| Start answer | "If the codescout-companion hook is active, end your turn". Also the 30-minute rule, and `sleep` or `timeout … until` as a background job for a wait on a time or a condition | `src/tools/run_command/inner.rs:324-335` |
| Session opener | "end your turn, and the companion hook wakes you. Do not poll. … Subagents get no wake." | segment `bootstrap-long-task-wake`, box `context-engineering/composition` |
| Poll answer | `jobs[]` with the handle, state and command. Nothing about a wake | `src/tools/run_command/mod.rs`, `envelope_keys` |
| `pgrep -f` guard | Refuses, before it runs, a wait loop that matches its own shell. The hint names `run_in_background` and "end the turn" | `src/tools/run_command/inner.rs:961-984`; `src/util/path_security.rs:2349` |
| `Monitor` refusal | The companion's mod refuses the native `Monitor` tool with the same advice: start a background job, end the turn, do not poll | claude-plugins, `codescout-companion/hooks/register.ts:940-952` |
| Background-start section | Not delivered, and not fetchable: `get_guide("progressive-disclosure")` answers "unknown topic" (called 2026-12-28) | `SECTION_WAIVERS`, `PUBLIC_GUIDE_TOPICS` in `src/prompts/mod.rs:569,650` |

The start answer is one text for every caller, so it also tells a **subagent** to end its turn, although no wake reaches a subagent. That is recorded as a friction in codescout commit `3a53331e3` (2026-12-28, not on this branch). This proposal changes nothing for subagents, so the friction stays open.

The waiver of that section still says "`get_guide` returns the section on request". That has been false since `d7822c29f` (2026-11-28).

**The real wake path** (claude-plugins, `codescout-companion/hooks/wake-on-job-end.mjs`):

1. The server writes a job record and names it in the start answer.
2. A `PostToolUse` hook with `asyncRewake` arms on that answer. It exits at once if the payload has an `agent_id`, so a subagent's job never arms a watcher.
3. It saves a map file for the session and handle, and a `<record>.watch` file that holds its pid.
4. At the job's end it claims `<record>.delivered` and wakes the session.
5. After 30 minutes it sends one "still running" wake and ends. A later read that names the handle arms a new watcher (`rearmTarget`).
6. Safety net: `wake-missed-jobs.mjs` reports an ended job that nobody announced, at the next prompt. That helps when a person is there to type, not in an unattended session.

So after a "still running" wake, **one read of the handle is required, not a fault.** An answer that discourages every read would break the re-arm.

## 2. The conflict

**No ADR covers this.** `codescout box knowledge/adr find` returned 0 of 39 live entries for `background job wake`, `run_in_background`, `pgrep` and `wake hook`. The conflict is between recorded rules and measurements.

| Record | What it says | What stands against it |
|---|---|---|
| [[2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63]] (queue: BL-53), "Re-check, fixed now" | At 5 or more polls per 100 starts and at least 10 polls, serve the background-start section again | The same entry: 0.5 per 100 without the section (436 starts, 19 sessions), 0.8 with it (929 starts, 51 sessions). "Polling vanished with the wake hook, not with the recipe" |
| Same rule, second trigger | `tail --pid` below 3 per 100 starts: re-examine the delivery of the no-wake section | Met: 12 of 1,182 is 1.0. But `6346bb3d2` (2026-11-28) had stopped that delivery, so a fall was to be expected |
| [[2026-12-01-sessions-poll-background-jobs-although-a-wake-hook-exists]] (queue: BL-89) | Closed `mitigated` on 2026-12-19. Main sessions, clean wake flow: 71.7% before, 87.4% and 85.8% after. Sleep, `tail --pid`, `Monitor` or `ScheduleWakeup` while a job was open: 17.2% before, 5.7% and 8.5% after | It uses transcripts of this project and another definition, so it neither confirms nor refutes the new rate. The task BL-89 is still open: it asks for a new run of the transcript mining, and nobody has done one for these windows. Its fallback is a line from the hook at the start of a job |
| A-57 (2026-11-26, box `codescout/prompt-hamsa`) | Operator: the no-wake section stays delivered. 9 of 10 runs waited correctly at the first try with it, 0 of 10 without it | A-62 (2026-11-28) removed the delivery and does not cite A-57. It tested transport only, and says so. A-57's own caveat: the `pgrep` guard refused all 10 runs without the section, and they then waited correctly |

The last row concerns waits on processes that `run_command` did **not** start. This proposal does not settle it.

**Rules that bound any answer at the poll:**

- `CLAUDE.md`, IRON LAW F: refuse only what cannot be read or undone. A poll is neither.
- IRON LAW A and D: one method per job, and every byte costs.
- [[2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays]]: claim only what is proven. That ADR is about negative results; it is used here by analogy.
- [[2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id]]: a call with no stamp counts as the parent. So "main agent" in the server's data can also mean "unknown".

## 3. What the numbers show

All figures are for Bucharest dates and builds that contain `bbbda3868`. Two definitions of a poll are in use:

- **Narrow** (the audit's): a foreground call with a numeric `sleep` and an `@bg_` handle.
- **Broad** (the words of the re-check rule): any `run_command` whose command holds `sleep` and `@bg_`.

**Dec 21-26, by journal.** The second journal is private; its counts were supplied by the coordinator and by the audit that is summarised in `3a53331e3`. This repository's counts were made again for this proposal, read-only.

| | This repository | Second journal | Both |
|---|---|---|---|
| Background starts | 341 (268 main, 73 subagent) | 841 (810 main, 31 subagent) | 1,182 (1,078 main, 104 subagent) |
| Polls, narrow | 10 = **2.9** per 100 | 105 = **12.5** per 100 | 115 = **9.7** per 100 |
| Polls, broad | 12 = 3.5 per 100 | 112 = 13.3 per 100 | 124 = 10.5 per 100 |
| Narrow polls by a main agent, per 100 main-agent starts | 10 = 3.7 | 105 = 13.0 | 115 = 10.7 |

**Dec 14-19, narrow:** 27 polls in 1,156 starts (2.3 per 100), both journals together. This repository has 3 in 753 (0.4). By subtraction, the second journal has 24 in 403 (6.0).

`tail --pid`, both journals: 1 in 1,156 starts, then 12 in 1,182 (1.0 per 100). In this repository, Dec 21-26: 6 in 341 (1.8).

**This repository, main agents in Claude Code only** (the scope of this proposal): 10 polls in 230 starts, 4.3 per 100. Of the other main-agent starts, 38 come from a client that this watcher does not serve.

Those 10 polls, in 5 sessions:

- 1 named a handle that the session had already polled; 5 came after another poll in the same session.
- 9 were on a job the main agent had started, less than 30 minutes old. The tenth start is not in the journal.
- 7 answers said the job was still running.
- 4 also ran a `grep`, and 6 named another program. These can be marker waits or mixed work; nobody judged them one by one.

**Supplied, slow calls across all builds of the second window:** 1,012 calls of 5 s or more with a numeric `sleep`; 869 classified as waits; 468 of those repeats; 344 of the 869 by subagents.

**Subagents** (supplied, same cohort). They poll files, not handles: 0 of the 115 polls are theirs. Of their 344 waits, 152 were on a codescout background job, and the same subagent had started 145 of those. The others were on a background job of the native shell (115), on something in the same call (23), or not traced (54). No journal records wakes. That a subagent gets none is known from the code, not from a count.

**What follows, and what does not:**

- The pooled count meets the recorded limit in the second window only. The second journal alone meets it in both windows. This repository meets it in neither. The re-check rule names neither a journal nor a client, and that is a gap in the rule.
- The rate rose in both journals. The cause is unknown: tasks, sessions and builds all changed. A few sessions do not explain it: the largest of the 34 holds 20 of the 115 polls (17%).
- The rates of 0.5 and 0.8 come from a `usage.db` that the source does not name further. They may not be like for like with a pooled rate.
- Subagents do not explain the 115 polls. That rests on the recorded identity: a subagent call that reached the server without identity counts as main.
- 468 of 869 (54%) covers all waits, subagents included. It is a ceiling, not a saving.
- 105 of 374 (28%) is the reach of any rule that needs a handle. The other 269 waits were linked to a job by file or process patterns, which is an inference (right in 23 of 24 sampled cases, checked by its author only). Of the 374, 14 began more than 30 minutes after the start, when a read may be needed to re-arm the watcher.
- No number here measures saved time, tokens or turns.

## 4. Can the server or a hook know that a wake is armed?

| Fact | Server | Companion | Limit |
|---|---|---|---|
| Watcher alive now | Could read `<record>.watch` and test the pid. Does not today | Yes; `rearmTarget` already does | The optional `v1` wake engine writes no `.watch`, so its watchers look absent |
| Wake will be delivered | No | No | See below |
| 30-minute limit, re-arm | Knows the job's age, not the watcher's | Can know both | The hook arms **after** the poll's answer is built. A server field could say "no watcher" just before one starts |
| Who started the job | No: `BackgroundJob` has no owner field (`src/tools/output_buffer.rs:590`) | Yes: only the main agent's starts in that session get a map file | A handle number can be reused after a server restart, so the record must be checked too |
| Who is calling | Mostly: an argument stamp, or a per-call record in auto mode (`src/tools/agent_records.rs`). Without either, a subagent looks like the parent | Yes: the agent id is in the event | A client without the companion gives neither |
| Hook absent, other client | Cannot tell "absent" from "not armed yet" | A missing hook prints nothing, so it makes no false promise | Codex and VS Code/Copilot do not use this watcher |
| Interactive or `claude -p` | No | Not checked today. A candidate exists: `CLAUDE_CODE_SESSION_ATTENDED` was 1 in interactive runs and 0 in `-p` runs on 2.1.311 and 2.1.318 (claude-plugins, `codescout-companion/contracts/fixtures/cs-verified`) | Must be verified on the current version |
| Marker before the job's end | No | No | The wake fires at the end or at 30 minutes, never at a log line |
| Intentional timing, or a test | No | No | The command text does not carry intent |

**Armed is not delivered:**

- Of armed jobs shorter than 30 minutes, all 833 have a claimed end wake. Of those that ran 30 minutes or longer, **43 of 56 ended with none**; the issue traces this to no read of the handle after the "still running" wake. That was measured on 2026-11-11, before the texts and the safety net were fixed. In the records on this machine on 2026-12-28 (all projects, oldest from 2026-12-23), all 94 armed jobs of 30 minutes or longer have a claimed end. A claim can come from the watcher or from the safety net at the next prompt; the records do not say which. "Claimed" is the watcher's own mark, not proof that the agent saw it (`docs/issues/2026-11-11-background-job-past-30-minutes-loses-its-end-wake-unless-the-handle-is-read-after-the-heartbeat.md`).
- In transcripts, 203 of 3,155 main-session starts (6.4%) and 77 of 1,089 (7.1%) had no wake. All but one were in files that got other wakes, so an absent hook is an unlikely cause. The real cause is unknown (the bug behind BL-89).
- In `claude -p` and the Agent SDK a wake is a stated non-goal, because Claude Code kills async hooks at teardown (`docs/superpowers/specs/2026-10-29-background-job-wake-design.md`, Non-goals). There, "end the turn" can end the run before the result is read.

The honest sentence is therefore "a watcher for this job is running", not "you will be woken".

## 5. Options compared

| | A. Keep | B. Re-serve the section (recorded remedy) | C. One line from the mod, after the poll | D. A field in the server's `jobs[]` | E. Refuse before the poll runs (server gate or mod) |
|---|---|---|---|---|---|
| Arrives | At the start of each job | At the first large `run_command` output of a session, whether or not a job exists | On the poll's answer | On the poll's answer | Before the poll |
| Evidence of effect | Clean flow 72% to 86-87%, not attributed | No benefit seen: 0.5 without, 0.8 with, at a near-zero rate | None | None | None for this shape |
| False positives | None new | Text for sessions with no job | Marker waits, timing, tests, `claude -p` | As C, plus callers with no identity | As C, and each one costs a turn |
| Can save the first wait | No | Perhaps | No | No | Yes |
| Cost | 0 | 1,563 B per delivery when it was removed | One line per eligible poll | One field per eligible poll | A retry per false positive |
| Owner | None | `src/prompts/mod.rs` and the composition box | claude-plugins: `codescout-companion/hooks/register.ts` with a check in `hooks/core/` | `src/tools/run_command/mod.rs`, which would have to learn the plugin's file format | `src/util/path_security.rs` and `inner.rs`, or the mod |
| To undo | Nothing | Restore the waiver and its test | Remove one check; the server is untouched | Remove a field that clients may read by then | Remove the gate |

- **B** repeats what the start answer already says, at a moment not tied to a job. A-62 called that a placement defect for the sibling section.
- **C** has the best facts and the smallest undo, but its benefit is unproven. In Claude Code, only the mod runs code after a call that can add text to the answer. `cs-post-tool.mjs` does that job for Codex only, and Codex does not use this watcher.
- **D** makes the server depend on the plugin's private files.
- **E** is not the same case as `pgrep -f`. That loop can **never** end, so refusing it loses nothing; a poll does end. Even that narrow guard has a recorded false positive ([[2026-12-27-run-command-refuses-a-one-shot-pgrep-f-as-a-wait-loop-when]]). In the mod, E would know the caller, as the `Monitor` refusal does. It would still hit marker waits, and it conflicts with IRON LAW F.
- **A line from the hook at the start of a job** (BL-89's fallback) would drop the condition "if the hook is active" from the start hint. Whether an `asyncRewake` hook can add text at that moment is recorded as not checked. It would repeat the start hint, so it is not recommended here either.

## 6. Proposed decision, in the local format

**Decision:** codescout keeps its current background-job guidance. Neither the background-start section nor an answer at the poll ships on the present evidence.

**Scope:** A main agent in Claude Code that waits in a foreground `run_command` on a `@bg_` job it started. Not covered: subagents (no change), waits on processes that `run_command` did not start, waits that name no handle, and other clients.

**Keep, amend or supersede:**

- **Keep** every ADR. None is amended or superseded.
- **Amend** the re-check rule in the bug entry behind BL-53. Only its remedy clause changes, from "serve … again" to: *"If the rate is 5 or more per 100 main-agent starts in Claude Code, with at least 10 polls, in one named journal, ask the operator about the silent measurement of the 2026-12-28 proposal. Do not re-serve the section on the rate alone."* The 1,000-start condition and the `tail --pid` trigger stay.
- **Supersede** nothing.

**Context:** Sections 2 to 4. A limit on a rate says "look again". It does not show that one named remedy works.

**Alternatives considered:** B to E and the line at the start of a job, in section 5. C is the only one worth measuring.

**Consequences:**

- Easier: no new surface, no false promise, no risk to the read that re-arms the watcher.
- Harder: main agents that poll keep polling. In the second journal that is about one poll per eight starts. The start answer stays wrong for subagents until its own friction is handled.

**Change scenarios absorbed:** if a client starts to report the delivery of a wake, or codescout gets a wake of its own, there is no text to retract.

**Revisit when:** the silent measurement passes its limits; or the cause of the missing wakes is found; or `claude -p` gets a wake. The rate alone is not a trigger: one journal is already over the limit.

**Confidence:** high that the recorded remedy lacks support; high that a hook can see "armed" and not "delivered"; medium that keeping is the better choice, because one journal polls a lot and the cost of a poll is not measured.

**Evidence:** `spawn_background_command` in `src/tools/run_command/inner.rs`; `envelope_keys` in `src/tools/run_command/mod.rs`; `SECTION_WAIVERS` in `src/prompts/mod.rs`; `rearmTarget` and `watch` in claude-plugins `codescout-companion/hooks/wake-on-job-end.mjs`; the entries linked in section 2.

## 6a. Agreed: raise the watcher limit from 30 to 120 minutes

**Why.** At 30 minutes the watcher wakes the session only to say "still running", and the session must then read the handle once to get another watcher. A higher limit removes that extra turn and that rule for most long jobs. It does not repair the 6 to 7% of missing wakes, and it does not address polling as such: 9 of this repository's 10 polls were on jobs younger than 30 minutes.

**How many jobs.** Finished job records on this machine, 2026-12-28, all projects:

| Duration | All | Armed (a watcher was attached) |
|---|---|---|
| Under 30 minutes | 949 | 720 |
| 30 to 120 minutes | 117 | 90 |
| 120 minutes or longer | 4 | 4 |

So 90 of the 94 armed long jobs would end while the first watcher still runs.

**An earlier choice.** The issue of 2026-11-11 left the default alone on purpose: a higher limit only moves the edge, and jobs of up to 770 minutes existed. The table shows that few jobs now pass 120 minutes. The re-arm rule stays for those.

**What must change, as a separate task:**

| Where | Change |
|---|---|
| claude-plugins `codescout-companion/hooks/hooks.json:75` | The hook `timeout` must be **above** 7,200 s, for example 7,500. Claude Code kills the watcher at the timeout, before it can say "still running" |
| `codescout-companion/hooks/wake-on-job-end.mjs:140-148` | Default 1,800 to 7,200 s; cap 7,000 to a value between 7,200 and the timeout |
| `codescout-companion/background-wake/engine.mjs:6,14` | The same default and cap for the `v1` engine |
| `codescout-companion/hooks/wake-missed-jobs.mjs:141` and the tests of all three | Texts and expected values that name 30 minutes, 1,800 or 7,000 |
| `src/tools/run_command/inner.rs:326` and `src/tools/run_command/tests.rs:2094-2098` | "30 minutes" in the start answer and its test |
| Box `context-engineering/composition`, segments `bg-job-step-end-turn` and `bg-no-wake-foreign-process` | "30 minutes" in the guide text |

**What gets worse.** A job that hangs is reported after 2 hours, not after 30 minutes. One idle watcher process per job lives up to four times longer. While old and new versions run side by side, the start answer and the watcher can name different limits.

**Check before release.** Only a `timeout` of 7,200 s was tried, and no test near that length is recorded. Run one real job of about 100 minutes and one that passes 120. The first must wake the session at its end; the second must bring the "still running" wake, not silence. If Claude Code refuses a timeout above 7,200 s, use 7,000 s (about 116 minutes): in these records that covers nearly the same jobs.

## 7. What to measure before any rollout

Each step needs the operator's word. The limits are proposals, not measured values.

**Step 1. Split the existing counts. No code.** Mostly done in section 3: the second journal passes the limit with main-agent calls, and no few sessions explain it. Still missing for it: starts by client, and how many polls came after another in the same session. The transcript mining that BL-89 asks for is also still to do. *Stop if fewer than 30% of polls had an earlier one in the same session: then a line after the poll has little to save.*

**Step 2. Silent measurement. Needs a small companion change that shows the agent nothing.** At each main-agent call that names a handle, record only whether the line **would** have fired. All of these must hold:

- no agent id on the call;
- a map file for this session and handle;
- a record of schema 1, state `running`, with its server alive;
- no `.delivered` file;
- a live pid in `.watch`;
- the command holds a wait;
- the session is attended, once that signal is verified.

This cannot be rebuilt from history, because the watcher file is deleted when the watcher ends. Afterwards, join each case to its outcome:

| Measure | Proposed limit |
|---|---|
| Eligible cases | At least 300, from at least 20 sessions |
| No wake reached the session, at the job's end or at 30 minutes | 0 of 300, which still allows a true rate of about 1% |
| The wait was for a marker, a set time or other work in the same command | At most 5%, on a sample marked by a person |
| A later poll followed in the same session, the most a line can save | At least 30% |

With 6 to 7% of starts known to get no wake, the second limit will probably fail until that cause is found. **Finding that cause may be worth more than any line about polling.**

**Step 3. Randomised trial of C.** Turn the line on for half of the sessions, chosen by a hash of the session. Compare later polls per eligible first poll, and count sessions that ended a turn and got no wake. This is the first design that could show cause: every earlier field measurement here was observational. *Withdraw the line if any session loses a result because of it.*

**Tests that C would need:** silent for a subagent, a dead watcher, a delivered job, a dead server, the `v1` engine, a missing map and an unattended session; the read after a "still running" wake still re-arms; a finished job gets no line. `wake-on-job-end.test.sh` already covers the subagent, stale-watcher and re-arm cases for the watcher itself.

## 8. Limits of this review

- The second journal's counts, the slow-call cohort and the subagent figures were supplied, not re-derived. The labels of that cohort ("wait", "repeat") were checked only by their author. This repository's counts are small (10 polls, 5 sessions).
- The job records of section 6a are a live cache of about five days. They include jobs of every project, and those with no watcher, such as a subagent's.
- The hook and mod behaviour was read from source, not run. Not tested: whether the mod can add a line to a `run_command` answer without disturbing the re-arm, and how `claude -p` behaves on the current Claude Code version.
- An independent reviewer read the first draft against the source and recounted this repository's figures. This version includes its corrections and the coordinator's split by journal. It was not reviewed a second time, and section 6a was written after that review.
- No model trial and no live change was made.
