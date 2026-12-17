---
kind: entry
status: open
title: Onboarding mines the user's past sessions in this project and proposes its working rules for confirmation
created: 2026-12-11
entry_kind: idea
log:
- '2026-12-11 open created codescout:bae29d7a-5d6a-4879-93b6-f30d3076c860'
source: operator, 2026-12-11, via the external consumer reply analysis
status_since: 2026-12-11
when: next
---

**Idea:** the `onboarding` tool also mines the user's own past Claude Code sessions in this project and proposes the project's working rules (merge target, release and push policy, test gate habits, where findings are filed), each with its evidence count, for the user to confirm before they become memories.

**What exists today:** `onboarding` (`src/tools/onboarding.rs`) gathers project facts (languages, entry points, hardware, memory state), writes the safe config and the `.gitignore` lines, and returns a prompt: two memories, the questions for the user, the commit line. The questions are asked cold: nothing reads what the user already decided in earlier sessions.

**What is missing:** a step that reads the user's transcripts for this project (local files only, private projects left out), mines the preferences their replies show, groups them into rules with a scope (this project or global) and a weight, and turns the confirmed ones into memories or laws. A project with no history skips the step.

**Evidence (2026-12-11, the external consumer repository):** the consumer's reply analysis judged 800 of the operator's replies across 13 projects and grouped the preferences into 55 rules with two or more supporting replies; 7 are about codescout alone (local merge into `experiments` ff-only and no PRs; no release unless asked; targeted tests and one full gate at the end; box readmes kept under the byte budget; internal patterns in `tool-usage-patterns`, not in agent prompts; no workarounds for mechanisms a migration removes; measure usage before removing a tool). Today these rules live in the operator's head and come back as corrections. Cost: about 0.02 USD per judged reply with claude-opus-5-5, plus one grouping call; a hand-read pilot of about 20 replies comes first. The scripts and results live in the external consumer repository, box `fury/measures` (entries `2026-12-11-reply-analysis-v1-55-of-the-operator-s-replies-are` and `2026-12-11-reply-analysis-v1-the-55-mined-preference-rules-proposals`), and the onboarding direction in `consumer/horizon` (`2026-12-11-self-mining-as-smart-onboarding-mine-a-user-s-own`).

**What would show it wrong:** users reject most proposed rules at the confirmation step, or a project's rules change faster than a re-run can follow.
