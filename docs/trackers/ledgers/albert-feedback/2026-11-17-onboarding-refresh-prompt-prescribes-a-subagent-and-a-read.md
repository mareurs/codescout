---
kind: entry
status: fixed
title: onboarding(refresh_prompt) prescribes a subagent and a read of every memory for a file of about 30 lines
build: afac1bb72
closed: 2026-11-19
created: 2026-11-17
entry_kind: friction
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-19 open -> fixed codescout:34e22b84-c16c-4cfb-ac74-479aa520d9b5'
severity: low
status_since: 2026-11-19
surface: onboarding(refresh_prompt) instructions
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-103, reported 2026-11-16.

**Did:** After `workspace(activate)` reported `system_prompt_stale` (v32 to v34), called `onboarding(refresh_prompt=true)` in a private project with 39 memory topics.

**Expected:** A lightweight refresh, as the response itself calls it, scaled to the work.

**Got:** "Spawn a general-purpose subagent with model=sonnet to regenerate the system prompt", and the refresh prompt lists one `memory(action="read")` per topic, all 39. Most topics in that project are dated session close-outs that never feed the Entry Points, Key Abstractions or Search Tips sections. In a setup where each subagent launch needs the user's explicit approval, the prescribed path is blocked. The agent did the refresh inline from the old prompt plus 3 relevant memories.

**Repro:** 1/1. Any project with a stale prompt version and many dated memories.

**Evidence:** None kept.

**Cost:** A decision detour. Following the instruction literally would cost a subagent plus 39 memory reads (one of them returned 116 lines).

**Known?** No open issue found in a quick search. Related, archived: `docs/issues/archive/2026-09-04-refresh-prompt-stamps-the-version-before-the-work.md`, `docs/issues/archive/2026-09-04-force-silently-discards-refresh-prompt.md`.

**Fixed 2026-11-19 in `75b387676`, verified live on that build:** the instruction now says to do the refresh inline, with a subagent as an option. The refresh prompt lists the four core topics (project-overview, architecture, conventions, gotchas) and one line that names the other topics (78 here, where it listed 81 reads before) and says how to list them; a store with none of the four still lists every topic. Code: `src/prompts/refresh_reads.rs`, `build_buffered_refresh_instructions` in `src/prompts/builders.rs`.

**Idea:** Offer the inline path when the old prompt exists (keep its project sections, refresh only the template parts). List only memories likely to contribute (overview, architecture, conventions, gotchas) and not every topic.

**Worked well:** The version stamp moved to 34 only after the new file was written and the project was re-activated. It was still 32 right after the refresh call.
