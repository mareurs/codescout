# Scribe fork — design

Status: draft for approval, 2026-11-24. Size: small change (one guide, one slice line, tests).

## Intent

An agent in the middle of brainstorming or implementing finds an issue. It must not stop. It starts a background fork, the *scribe*, and continues. The fork has the whole conversation, so it files the tracker entry. The parent never reads the box rules, and its context stays on the work.

The user also wants the pattern to grow: later jobs (close a batch, promote entries, migrate a flat tracker) are new sections of the same guide.

## Goals

- The parent spends one call to hand off a tracker edit, and does not wait.
- The box rules (verbs, git lines, key rules) load in the fork, not in the parent.
- One guide holds the contract. A new tracker job adds a section, not a new surface.

## Non-goals

- No new tool, no hook, no MCP `prompts` capability. `get_info` in `src/server.rs` enables tools and resources only.
- The scribe does not edit code and does not continue the parent's task.
- Harnesses without a fork (Codex) keep working: the guide tells the agent to make the edit itself at its next pause.

## Anti-goals

- A fork for a one-line note. A fork re-reads the parent prefix, so a single `box add` is cheaper inline. The guide sets the threshold: hand off when the job takes more than about two calls or needs judgment from the conversation.
- A scribe that files noise. It files only what the brief names.

## Evidence

A skill with `context: fork` does not give a fork. Two headless runs, with the canary `PELICAN-7421` in the session prompt, both returned `NONE`, and the subagent said it was a subagent (`context: fork`, then `context: fork` plus `agent: fork` with `CLAUDE_CODE_FORK_SUBAGENT=1`). One sample each, headless only. The `Agent` tool with `subagent_type: "fork"` is the one route that carries the conversation. It shares the parent's prompt cache, runs in the background and cannot start a fork (`docs/trackers/fork-prompt-cache-research-2026-10-09.md` in claude-plugins).

## Approaches

| | Route | Trade |
|---|---|---|
| **A (chosen)** | Guide `scribe` in codescout, one line in the `server_instructions` slice | One file and one line. The agent must remember the line. |
| B | Skill in the companion plugin | The skill body loads into the parent, which is the cost to avoid. A skill cannot run a history-carrying fork (Evidence). |
| C | Hook that nudges on a finding | A moving part that guesses what a finding is. Add it later only if agents forget A. |

## Design

**The guide** `src/prompts/guides/scribe.md`, repo-neutral (README rule 10), current situation only (rule 9):
- *Launch (parent):* `Agent(subagent_type="fork", prompt="Scribe: <what to file, which box>. Read get_guide('scribe').")`. The fork has the conversation, so the brief names the job, not the facts.
- *Contract (scribe):* use the `codescout box` verbs; run every git line a verb prints, with explicit paths (`git add -- <path>`, `git commit -m … -- <path>`); never `git add -A`; touch no code and no file the parent is editing; do not continue the parent's task; when a decision is not yours, write nothing and say so in the reply.
- *Reply:* at most three lines: the keys filed, the paths committed, anything refused.
- *Without a fork:* make the edit yourself at the next pause.

**One writer.** While a scribe runs, the parent writes to no box and commits no box path. A second finding waits for the scribe's end notice. Whether `SendMessage` can reach a running fork is not verified here.

**The slice line.** The `Deeper guidance` list in `src/prompts/source.md` gains one entry. The line must carry the whole trigger, because the parent reads nothing else before it decides: *when* (a finding mid-task) and *how* (fork, background). The topic is pull-only: no tool call marks the moment of a finding. It goes in `prompts::PULL_ONLY_GUIDE_TOPICS` with that reason. The `get_guide` topic enum gains `scribe`.

## Budgets and tests

- The slice cap is 1900 characters (`source_md_under_cap`). The line must fit by a net-neutral edit. The builder derives the headroom and does not cite it.
- `every_guide_topic_is_triggered_xor_declared_pull_only`, `no_guide_names_a_path_or_field_only_this_repo_has` and `declared_sections_are_within_the_size_cap` must stay green.
- Acceptance check, behavioral: a headless session is given a task in which a bug surfaces mid-way. Pass: the agent starts one background fork, finishes its own task, and the box holds the entry with a commit that names only its paths. Fail: the agent files inline, forks for a one-line note, or never forks. Run it at n=3.

## Left to the builder

- The exact slice wording, within the cap.
- The threshold wording for inline versus fork.
- Whether the cost of a fork against inline holds for a typical job. Measure it once.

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

**Reading.** Under the plan's rule (two or more runs fail on the trigger), the slice line is the cause. The guide and the fork contract work. Approach C, a hook that nudges at the moment of a finding, is the next step, or a stronger line with a stated threshold. Not tested: whether stronger wording alone triggers a fork, and whether an agent forks in a longer task where a finding costs more calls.
