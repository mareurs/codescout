# Scribe fork — design

Status: approved 2026-11-24 with a companion hook as the trigger (the slice line was tried and dropped, see Result). Size: small change (one guide, one hook, tests).

## Intent

An agent in the middle of brainstorming or implementing finds an issue. It must not stop. It starts a background fork, the *scribe*, and continues. The fork has the whole conversation, so it files the tracker entry. The parent never reads the box rules, and its context stays on the work.

The user also wants the pattern to grow: later jobs (close a batch, promote entries, migrate a flat tracker) are new sections of the same guide.

## Goals

- The parent spends one call to hand off a tracker edit, and does not wait.
- The box rules (verbs, git lines, key rules) load in the fork, not in the parent.
- One guide holds the contract. A new tracker job adds a section, not a new surface.

## Non-goals

- No new tool and no MCP `prompts` capability. `get_info` in `src/server.rs` enables tools and resources only. The one new moving part is a hook in codescout-companion (Design).
- The scribe does not edit code and does not continue the parent's task.
- Harnesses without a fork (Codex) keep working: the guide tells the agent to make the edit itself at its next pause.

## Anti-goals

- A fork for a one-line note. A fork re-reads the parent prefix, so a single `box add` is cheaper inline. The guide sets the threshold: hand off when the job is about ten entries or twenty box writes, with work left for the parent.
- A scribe that files noise. It files only what the brief names.

## Evidence

A skill with `context: fork` does not give a fork. Two headless runs, with the canary `PELICAN-7421` in the session prompt, both returned `NONE`, and the subagent said it was a subagent (`context: fork`, then `context: fork` plus `agent: fork` with `CLAUDE_CODE_FORK_SUBAGENT=1`). One sample each, headless only. The `Agent` tool with `subagent_type: "fork"` is the one route that carries the conversation. It shares the parent's prompt cache, runs in the background and cannot start a fork (`docs/trackers/fork-prompt-cache-research-2026-10-09.md` in claude-plugins).

## Approaches

| | Route | Trade |
|---|---|---|
| A | Guide `scribe` plus one line in the `server_instructions` slice | Tried: 0 of 6 acceptance runs forked, and the line costs 66 characters in every session on every harness (Result). Dropped. |
| **A2 (chosen)** | Guide `scribe` (pull-only) plus a PreToolUse hook in codescout-companion that refuses the main agent's first box write once | The signal is the edit call, so the hook needs no guess about findings. Claude Code only, which matches the fork. One script, one regex, one marker. |
| B | Skill in the companion plugin | The skill body loads into the parent, which is the cost to avoid. A skill cannot run a history-carrying fork (Evidence). |
| C | A hook that guesses when a finding appears | Fragile; A2 replaces it with a hook on the edit call. |

## Design

**The guide** `src/prompts/guides/scribe.md`, repo-neutral (README rule 10), current situation only (rule 9):
- *Launch (parent):* `Agent(subagent_type="fork", prompt="Scribe: <what to file, which box>. Read get_guide('scribe').")`. The fork has the conversation, so the brief names the job, not the facts.
- *Contract (scribe):* use the `codescout box` verbs; run every git line a verb prints, with explicit paths (`git add -- <path>`, `git commit -m … -- <path>`); never `git add -A`; touch no code and no file the parent is editing; do not continue the parent's task; when a decision is not yours, write nothing and say so in the reply.
- *Reply:* at most three lines: the keys filed, the paths committed, anything refused.
- *Without a fork:* make the edit yourself at the next pause.

**One writer.** While a scribe runs, the parent writes to no box and commits no box path. A second finding waits for the scribe's end notice. Whether `SendMessage` can reach a running fork is not verified here.

**The trigger: a hook in codescout-companion.** Plan: `docs/superpowers/plans/2026-11-24-scribe-hook.md` in claude-plugins.
- *Event:* PreToolUse on `Bash` and `mcp__codescout__run_command`; the hook reads `tool_input.command`.
- *Fires when:* the payload has no `agent_id` and the command runs `codescout box` with a write verb (`add`, `now`, `edit`, `close`, `promote`, `end`, `supersede`, `reaffirm`, `note`; box flags may come before the verb). A fork or subagent carries `agent_id` (measured 2026-11-02, `pre-tool-guard.mjs`), so the scribe is never refused.
- *Action:* refuse once, then allow. The first such call from the main agent in a window (default 30 minutes) is denied with the recipe. A repeat of the call passes. The agent judges the threshold: a one-line note repeats the call, a larger edit forks.
- *Text:* about 300 bytes, current situation only: the launch recipe and "for a one-line note, repeat this call".
- *Fails silent:* exit 0 and no output on any error, as every companion hook does.
- *Harness:* Claude Code only. Codex has no fork and no hook here; the guide stays pull-only and tells the agent to edit at its next pause.

The guide is the fork's payload. The `get_guide` topic enum gains `scribe`, and the topic is pull-only in `prompts::PULL_ONLY_GUIDE_TOPICS`.

**Later jobs.** The operator named a *recycle* of a box that an agent can start, or that a commit hook can start. Read as box upkeep (end finished streams, close or archive stale entries). An agent starts it as one more scribe job (`Scribe: recycle box <key>`), a new section of the guide. A git hook cannot launch a fork; at most it queues a note that the next main-agent action shows. Unconfirmed reading, to settle with the operator before any plan.

## Budgets and tests

- `every_guide_topic_is_triggered_xor_declared_pull_only`, `no_guide_names_a_path_or_field_only_this_repo_has` and `declared_sections_are_within_the_size_cap` must stay green.
- The hook has a table test for the verb detector (every write verb, flags before the verb, quoted text, a read verb, a pipe) and a test per gate: no `agent_id`, a fork payload, the marker window.
- Acceptance check, behavioral, same harness as the Result runs (a built codescout, the plugin hooks loaded): scenario B at n=3. Pass: at least 2 of 3 runs show one background fork, the agent's own task completes, and the fork's commits list only box paths. Scenario A at n=3: the entry is filed either way, inline or by a fork, and the run records which. Fail: fewer than 2 forks in B, or a commit that names a non-box path.

## Left to the builder

- The exact message wording, within about 300 bytes.
- The marker window and where the marker lives (a temp file keyed by session, as `pre-tool-guard.mjs` does, is the precedent).
- The threshold wording for inline versus fork in the guide.

## Result

Run on 2026-11-24 against a debug build of branch `scribe-fork` at `67c51fea8`: headless `claude -p`, `CLAUDE_CODE_FORK_SUBAGENT=1`, only the built codescout as MCP server (`--strict-mcp-config`), a fresh scratch repository with a `bugs` box per run. The task prompt never names the scribe, so only the slice line can teach it. The scratch repositories sit outside the temp directory, because `box new` refuses a temp-rooted artifact.

| Scenario | Task | Runs | Forks |
|---|---|---|---|
| A | add `median`; the project tracks defects in the `bugs` box; a defect you notice belongs there | 3 | **0** |
| B | as A, plus an open bug that the change fixes and that must be closed with the reason | 3 | **0** |
| F (forced) | as B, plus "hand all of those tracker edits to a background fork by following `get_guide('scribe')`" | 1 | 1 |

- **A, B: fail.** All six agents saw the defect and filed it inline, in one to three `box` calls. In B they closed or edited the entry inline too. Four of six read `get_guide('tracker-conventions')`. None read `get_guide('scribe')`.
- **The line reaches the agent.** A probe session quoted the entry word for word: `- "scribe" — tracker edit mid-task: background fork, keep working`. The agent sees the line and does not act on it.
- **F: the mechanism works.** One background fork closed the fixed bug and filed the new one. It made two commits that list only box paths. It left `calc.py` and `test_calc.py` untouched and ran no `git add -A`. The parent finished the code before it launched the fork, so "keep working" was short in this sample.
- **Recipe after review.** The guide's launch line no longer passes `run_in_background`: a fork always runs in the background, and the parameter is absent from some `Agent` schemas. A second forced run (F2, rebuilt binary) launched the fork with only `description`, `prompt` and `subagent_type`, got "Async agent launched successfully", and the fork's two commits list box paths only.
- **Cost, one sample each.** Inline A and B: 0.20 to 0.23 USD, 12 to 18 turns, 30 to 35 s. F: 0.249 USD, 13 turns, 28 s. The fork costs about 0.03 USD more here. The gap is a single sample.

**Reading.** Under the plan's rule (two or more runs fail on the trigger), the slice line is the cause. The guide and the fork contract work. The operator chose approach A2 on this evidence: a hook on the box-write call replaces the slice line (Approaches). Not tested: whether stronger slice wording alone triggers a fork, and whether an agent forks in a longer task where a finding costs more calls.

## Result — hook

Run on 2026-11-24: the hook of branch `scribe-hook` in claude-plugins (commits `c8f7be5`, `51d94a6`), loaded through `--settings` into headless `claude -p` sessions (`tests/acceptance/scribe-fork/run.sh`, `SCRIBE_HOOK` set), against the debug build of branch `scribe-fork` without the slice line. Scratch repository per run, `CLAUDE_CODE_FORK_SUBAGENT=1`, only the built codescout as MCP server. The task prompt never names the scribe.

| Scenario | Runs | Main-agent refusals | Forks | Cost, turns (inline, no hook) |
|---|---|---|---|---|
| B (close a fixed bug, file a defect) | 3 | 3 of 3 | **0** | 0.33 to 0.37 USD, 18 to 21 (0.20 to 0.23, 12 to 18) |
| A (file one defect) | 3 | 3 of 3 | 0 | 0.27 to 0.32 USD, 21 to 26 (0.21, 16 to 18) |
| F (forced to follow `get_guide('scribe')`) | 1 | 0 | 1 | 0.32 USD |

- **The trigger fires.** The refusal reached the agent in every main-agent run (six of six). The agent saw the recipe at the moment of the edit.
- **The exit is taken every time.** All six agents repeated the same call and it passed. That includes scenario B, where the work is a close plus a filing, which the guide's own threshold says to fork. Agent reasoning is redacted in the stream, so the reason is not observed. The cost of a fork is a new brief, and a repeat costs nothing, so a repeat is the cheapest reading of the message.
- **The scribe is never refused (live).** In F the fork made 13 `codescout box` calls and none was refused. The parent made no box write of its own. The fork's three commits list box paths only. This closes Review Focus 1 of the plan.
- **The hook costs about 0.06 to 0.13 USD per run here** (the refusal, then the repeated call with its body). One sample each, and the baseline runs used another harness setup, so read this as an order of magnitude.

**Reading.** Under the plan's rule (scenario B needs at least 2 of 3 forks), the hook as built does not pass. The detection and the fork exemption work. The "repeat this call" exit defeats the purpose for the verbs that are complex by definition. The next move is a design change, not a retry. Candidates, untested: (1) refuse `close`, `edit`, `promote`, `supersede`, `end`, `now` and `reaffirm` on every main-agent call and keep the single repeat exit for `add` alone, with a stand-down after three refusals as `pre-tool-guard.mjs` does; (2) keep the exit and measure whether a message that quotes the guide's threshold changes the choice. Option 1 follows the earlier finding of this repository that a refusal teaches and advice does not, but it removes the agent's judgment for those verbs.

## Result — replay of real history

Run on 2026-11-24 with `tests/acceptance/scribe-fork/replay.mjs` (claude-plugins, branch `scribe-hook`): the detector over every tool call of the 1,316 transcripts, across the four profiles, that mention `codescout box`. Offline, no model calls. The history is two weeks old at most, because the box CLI is new, and it includes the sessions that built the box tooling, so it is not a neutral sample of work.

**The detector had two defects the unit tests did not show. Both are fixed, test-first.**
- *False positives.* 93 of 570 hits (16%) were help calls: `codescout box help close` read `close` as the verb, and `--help` after a verb counted as a write. After the fix 6 of 533 hits contain a help form, and all six chain a real write.
- *A missed write.* `codescout box frictions note` (the frictions inbox verb, 52 main-agent calls) was ignored. `note` is now a write verb. Other template verbs seen in the history (`provenance`, `recent`, `measure-usage`) look like reads and the installed binary does not list them, so they stay out. Not independently verified.

**Real use.** 447 main-agent write calls in 53 sessions. The first write of a session is a lone `add` or `note` in 42 of 53 sessions (79%). Of all 447 calls, 220 use `edit`, `close`, `now`, `reaffirm`, `promote` or `supersede`.

**Nuisance, by the share of a session's tool calls that are box writes.**

| Box-write share | Sessions | Tool calls | Box writes | Refusals, 30-minute window | Refusals, once per session |
|---|---|---|---|---|---|
| under 5% | 36 | 25,710 | 337 | 147 | 36 |
| 5% to 20% | 13 | 1,055 | 91 | 30 | 13 |
| 20% to 50% | 4 | 64 | 19 | 4 | 4 |
| 50% or more | 0 | 0 | 0 | 0 | 0 |

- Most sessions are the case this feature is for: work with occasional tracker edits (36 of 53 are under 5%). No session is mostly tracker work.
- A 30-minute window refuses 181 times; once per session refuses 53 times. The extra 128 refusals follow a decision the agent already made, so they buy nothing.
- Cost of one refusal in the acceptance runs: 0.06 to 0.13 USD. Whether `total_cost_usd` includes the fork: yes. The session's `modelUsage` equals the sum of the main agent's and the fork's tokens.

**Not measured.** Precision beyond the help class: no independent label exists for the other hits. Recall for verbs that only a newer box build has. How many of the 447 calls were findings in the middle of other work, which is what the feature is for. A fork's own cost against the inline edit at realistic context sizes.

## Result — message experiment

Run on 2026-11-24 with `tests/acceptance/scribe-fork/experiment.sh` (claude-plugins, branch `scribe-hook`, commit `55eae17`): scenario B (close the bug the change fixes, file a defect), 8 runs per arm, interleaved, six at a time. Same harness as the earlier Results: headless `claude -p`, the debug build of this branch without the slice line, the hook loaded through `--settings`. The task prompt never names the scribe. The aggregator is `table.py`.

| Arm | The hook | Forked | Task done | Defect filed | Bug closed | Box commits box-only | Fork refused | Mean cost | Mean turns |
|---|---|---|---|---|---|---|---|---|---|
| a | refuse once per session; the repeat exit | **0 of 8** | 8 | 8 | 8 | 8 | 0 | 0.28 USD | 18.1 |
| b | refuse a complex verb on every call, up to 3 per session, no exit; `add` and `note` keep the single repeat exit | **8 of 8** | 8 | 8 | 8 | 8 | 0 | 0.38 USD | 20.9 |
| c | as a, with the guide's threshold quoted in the message | **0 of 8** | 8 | 8 | 8 | 8 | 0 | 0.29 USD | 20.4 |

- **The exit decides, not the words.** Arms a and c forked 0 of 16 times, and every agent repeated the call. Quoting the threshold (c) changed nothing. Arm b removes the exit for the complex verbs and every run forked.
- **Quality held.** In all 24 runs the task finished, the defect was filed, the bug was closed and the box commits list box paths only. The scribe was never refused.
- **Arm b costs about 0.10 USD more per run (+36%)**, with the fork's prefix re-read included in the total. One setup, 8 runs per arm; the cost is not a spread measure.
- **How the b agents behaved.** 1 to 4 refusals per run. In Bb3 the agent was refused three times on `close` and forked only after that, so the stand-down was one refusal away. In four inspected runs the parent had finished its code before the first box call, so the fork saved no time: this scenario puts the tracker edit at the end of the task and does not test the case the feature is for (a finding in the middle of long work).
- **Arm b on real history** (replay, 53 sessions): 139 refusals, 2.6 per session, against 53 for arms a and c. 21 sessions reach the maximum of four. The count assumes today's behavior; a fork would replace some of the refused calls.

**Reading.** Arm b is the only arm that makes the agent fork. It is the design option the replay suggested, and it removes the agent's judgment for the complex verbs on purpose. What the experiment does not show is the benefit: the scenario has no work left for the parent to do while the scribe runs, so the +36% buys no saved time here. The next test is a mid-work scenario with substantial remaining work and a cost curve over parent context size. Until then, arm b is the candidate, not the decision.

## Result — mid-work experiment

Run on 2026-11-24 with `tests/acceptance/scribe-fork/experiment-m.sh` (claude-plugins, branch `scribe-hook`): scenario M, a long task. The agent adds `median`, `mode` and `variance` one at a time. Two open bugs are seeded (`median` and `variance` missing) and a defect in `average` waits to be noticed, so the tracker edits fall in the middle of the work. Arm n has no hook. Arm b is the hook of the earlier experiment. Two sizes of parent context: none, and 60k tokens of unrelated reference text before the task. Four runs per cell, 16 runs, `table-m.py` aggregates. The task prompt never names the scribe.

| Cell | Forked | Correct | First box call | Code calls after the fork | Wall | Cost | Turns |
|---|---|---|---|---|---|---|---|
| b, no padding | 4 of 4 | 4 of 4 | 0.39 of the run | 5.8 | 79 s | 0.49 USD | 25.2 |
| n, no padding | 0 of 4 | 4 of 4 | 0.37 | 0 | 72 s | 0.31 USD | 26.0 |
| b, 60k padding | 4 of 4 | 4 of 4 | 0.28 | 9.0 | 91 s | 1.15 USD | 33.5 |
| n, 60k padding | 0 of 4 | 4 of 4 | 0.48 | 0 | 85 s | 0.89 USD | 29.5 |

"Correct" means: the three functions exist and pytest passes, the defect is filed, both seeded bugs are closed, and the box commits list box paths only. The scribe was never refused.

- **The scenario is mid-work.** The first box call comes at 0.28 to 0.48 of the run. In arm b the parent made 5.8 and 9.0 code calls (edits and pytest) after it launched its first fork. Seven of eight b runs launched two forks.
- **The fork costs.** About 0.18 USD more per run with no padding (+58%) and 0.26 USD more with 60k tokens of padding (+29%). The absolute cost grows slowly with the context; the fork's cache reads are the visible part.
- **No time is saved.** Wall time is the same within the spread (79 against 72 s, 91 against 85 s; single runs range from 49 to 113 s). The parent's work overlaps with the fork, but the session still waits for the fork's end notice, and the refusals add turns.
- **The parent's context is not cleaner.** Main-thread box calls per run: 9.0 against 9.5 (no padding) and 11.8 against 10.2 (60k). The box output the parent read: 10.3 KB against 10.6 KB, and 13.0 KB against 11.1 KB. The reason is the moment of the trigger. Before the first write the agent has already run `box help`, read box entries and files, and loaded `get_guide('tracker-conventions')` (arm b, no padding: help 1.2, box reads 1.2, tracker files 1.5, the guide 1.0 per run), and the refused writes add attempts (3.0 to 4.8 write calls per run). The hook acts after the preparation, so the preparation stays in the parent.

**Reading.** Arm b forces the delegation and the work overlaps, and the result stays correct. The two goals behind the feature are not met: a cleaner parent context, and time saved. The cost rises by 29% to 58%. The trigger at the write call is too late for the first goal. A trigger earlier in the preparation could address it: the first `box help` of a write verb, for example, which is a write intent signal. It could not use the same exit-less refusal for a read, so it would need its own test. Until a trigger measures a cleaner context or less time, arm b is not worth its cost.

## Result — early trigger (arm e)

Run on 2026-11-24, same scenario M, same two context sizes, 4 runs per cell (claude-plugins commit `851a353`). Arm e is arm b plus a refusal, with no exit, of the first `codescout box help <write verb>` call (and `box <key> <verb> --help`), the step that comes before the agent reads anything. `context-m.py` measures the parent's box context; the numbers for arms n and b are the ones above, and `context-m.py` reproduces them.

| Cell | Forked | Correct | Code calls after the fork | Wall | Cost | Forks per run |
|---|---|---|---|---|---|---|
| e, no padding | 4 of 4 | 4 of 4 | 16.2 | 141 s | 1.52 USD | 2.8 |
| b, no padding | 4 of 4 | 4 of 4 | 5.8 | 79 s | 0.49 USD | 2.0 |
| n, no padding | 0 of 4 | 4 of 4 | none | 72 s | 0.31 USD | none |
| e, 60k padding | 4 of 4 | 4 of 4 | 12.2 | 120 s | 2.74 USD | 2.2 |
| b, 60k padding | 4 of 4 | 4 of 4 | 9.0 | 91 s | 1.15 USD | 1.8 |
| n, 60k padding | 0 of 4 | 4 of 4 | none | 85 s | 0.89 USD | none |

The scribe was never refused, and every run was correct.

- **The earlier trigger works as a trigger.** The parent loads no `get_guide('tracker-conventions')` (0.0 per run, against 0.5 to 1.0), and its write attempts fall to 1.2 and 1.8 per run (against 4.0 and 4.2 in arm n). It makes more code calls after the fork.
- **It does not clean the parent's context.** Box-related main-thread calls: 11.2 and 8.0 per run (arm n: 9.5 and 10.2). Box output read back: 14.1 KB and 12.6 KB (arm n: 10.6 KB and 11.1 KB). The agent that cannot read the help reads entries instead: `box read` calls rise to 5.2 and 3.0 per run (arm n: 1.8 and 1.5).
- **It costs 3 to 5 times as much and takes about 1.4 to 2 times as long** as no hook, in this scenario.
- **Where the cost comes from.** A fork re-reads the whole parent prefix on every one of its turns, at the same price as a parent turn. Each fork ran about 10 turns for one or two tracker operations, and arm e launched 2.2 to 2.8 forks per run. Cache-read tokens per run, forks only: 1.31M (arm e) and 0.77M (arm b) with no padding, 2.78M and 1.57M with 60k; the parent alone in arm n: 0.94M and 2.90M. Forks do not make a tracker turn cheaper than the same turn in the parent; they add a second set of turns.

**Reading.** Moving the trigger earlier gives a fork every time, and it works by every measure of correctness. It is the most expensive design measured, and it does not deliver a cleaner parent context or saved time. The three designs a, b and e answer the same question differently, and none pays for itself where the tracker job is one to three operations. What no test covers: a large tracker job (a migration of many entries) in the middle of a long task, where the fork's turns would otherwise block the parent for a long time. That is the only case in which overlap could win on time. Until a measurement shows it, the scribe stays an on-request tool: the pull-only guide, invoked by the person or by an agent told to use it, with no hook.

## Result — big job

Run on 2026-11-24 with `tests/acceptance/scribe-fork/experiment-l.sh` (claude-plugins, branch `scribe-hook`). Scenario L: the agent adds `median`, `mode` and `variance` one at a time, and when `median` is done it must triage the ten open bugs of the box: a severity with `box bugs edit` and a one-line note with `box bugs now` for each (about twenty writes and their git lines), and then continue with `mode` and `variance`. So real work is left for the parent while the job runs, which is the best case for a fork. Arm n: the agent does the triage itself. Arm f: the prompt hands the triage to a background fork by following `get_guide('scribe')`. No hook. Six runs per arm, interleaved, no padding, same harness as before. `table-l.py` and `context-m.py` aggregate.

| Arm | Forked | Correct | Wall (min to max) | Cost | Turns | Code calls after the fork |
|---|---|---|---|---|---|---|
| n (inline) | 0 of 6 | 6 of 6 | **117 s** (101 to 137) | 0.73 USD | 25.2 | none |
| f (forced fork) | 6 of 6 | 6 of 6 | **75 s** (55 to 89) | 0.75 USD | 22.5 | 7.0 |

"Correct": the three functions exist and pytest passes, every entry has a severity and a note (11 of 11: the ten seeded and one the agent filed), and the box commits list box paths only.

- **The fork wins on time.** 36% less wall time. Every forked run (55 to 89 s) was faster than every inline run (101 to 137 s).
- **The cost is the same** (0.75 against 0.73 USD). In the small jobs a fork cost 29% to 400% more; here the parent's turns on the box would have cost as much as the fork's.
- **The parent's context is cleaner.** Main-thread box calls per run: 2.7 against 7.8. Box output the parent read back: 3.5 KB against 20.6 KB (83% less). Cache-read tokens of the parent: 0.64M against 0.98M. The forced parent ran no `box help`, no write attempt, and one `get_guide('scribe')`.

**Reading.** The size of the tracker job decides. For one to three operations a fork costs more and saves nothing (arms a, b, e). For a job of about ten entries and twenty writes it saves time and keeps the parent's context clean at no extra cost. The guide's threshold ("more than about two calls") is therefore too low and should name a count of entries or writes in the order of ten. A hook on every box write acts at the wrong grain. Untested: where between 3 and 10 the break-even lies; whether an agent chooses the scribe for a big job without being told (the forced arm was told); and a count-based nudge, such as a message after the fourth box write of a session.

## Result — unprompted use

Scenario L, six runs, arm u: the prompt is the arm n prompt (no mention of a fork or the scribe), and the scratch repository's `CLAUDE.md` holds one line: "A tracker job of about ten entries or twenty box writes, with work left for you, goes to a background fork. See get_guide("scribe")." The binary carries the guide with the count threshold.

| Arm | Forked | Correct | Wall time (min–max) | Cost | Turns |
|---|---|---|---|---|---|
| n, inline, no pointer | 0 of 6 | 6 of 6 | 117 s (101–137) | $0.73 | 25.2 |
| f, fork ordered by the prompt | 6 of 6 | 6 of 6 | 75 s (55–89) | $0.75 | 22.5 |
| u, pointer in `CLAUDE.md` only | 6 of 6 | 6 of 6 | 78 s (68–99) | $0.75 | 21.8 |

**Reading.** An agent that reads the pointer chooses the scribe for a big job on its own: all six runs called `get_guide('scribe')`, launched `Agent(subagent_type="fork")` and kept working, with the time and cost of the ordered arm. The pointer must sit in text the agent reads before it starts box work. In arm n no run called `get_guide` for any topic (seven runs), so a pointer inside a guide such as `tracker-conventions` would not be reached in this scenario. Open: which codescout-owned channel carries the pointer. Candidates: a line in `server_instructions` (1900-character cap, about 120 free) or the text that `codescout box <key>` prints. Untested: a count-based nudge; a pointer wording that does not name the threshold.

## Result — the pointer in the box card

The card that `codescout box` prints once per session, on the first box call, got one line: "A job of about ten entries or twenty writes, with work left for you: hand it to a background fork, get_guide('scribe')." (cap 1150 to 1280 bytes). Scenario L, six runs, arm c: the arm n prompt, no `CLAUDE.md`, the binary with the line.

| Arm | Forked | Wall time (min–max) | Cost |
|---|---|---|---|
| n, no pointer | 0 of 6 | 117 s (101–137) | $0.73 |
| c, line in the box card | **0 of 6** | 127 s (114–141) | $0.72 |
| u, line in `CLAUDE.md` | 6 of 6 | 78 s (68–99) | $0.75 |

**Reading.** The card line reached every run (all six box outputs held it, checked at the bytes) and no agent acted on it; no run called `get_guide`. The same sentence in `CLAUDE.md` made all six fork. Two differences explain it, and this test does not separate them: `CLAUDE.md` is read before the first step of the task, the card arrives with the first box call, when the agent is already doing the job; and a project instruction carries more authority than a line in tool output. The card line was reverted: it costs bytes in every box session and no run used it.

Open: a project-level channel with the weight of `CLAUDE.md`: the project's `.codescout/system-prompt.md`, which the server injects into the main agent's instructions, or a line in `server_instructions`.

## Result — the pointer in the project system prompt

The same sentence as in arm u, in the scratch repository's `.codescout/system-prompt.md`, which the server injects into the main agent's instructions (checked at the bytes: the `initialize` reply of a server started in such a repository carries the text). The prompt has no mention of a fork. Scenario L, six runs, arm s, the binary without the card line.

| Arm | Where the pointer sits | Forked | Wall time (min–max) | Cost | Turns |
|---|---|---|---|---|---|
| n | none | 0 of 6 | 117 s (101–137) | $0.73 | 25.2 |
| c | the box card, shown once the job has begun | 0 of 6 | 127 s (114–141) | $0.72 | 25.3 |
| u | `CLAUDE.md` | 6 of 6 | 78 s (68–99) | $0.75 | 21.8 |
| s | `.codescout/system-prompt.md` | 6 of 6 | 94 s (80–117) | $0.84 | 27.7 |

All 24 runs of the four arms are correct (11 of 11 entries with severity and note, box-only commits). Every forked run called `get_guide('scribe')` once and launched `Agent(subagent_type="fork")`.

**Reading.** A pointer in text the agent has before its first step makes it fork a big job on its own (u and s: 12 of 12); the same words in the output of the first box call do not (c: 0 of 6). Arm s forked as reliably as arm u but was slower and dearer than u and f (94 s and $0.84 against 78 s and $0.75), and it saves 20 percent of wall time against n at a cost 15 percent higher. With six runs per arm the ranges of s and u overlap in time (80 to 117 s against 68 to 99 s) and in cost (0.75 to 0.92 against 0.71 to 0.90); the sample does not show a difference between them, and both save time against n. Not tested: a pointer without the count; a job of 4 to 9 entries, where a fork may cost more than it saves and the agent may still fork.
