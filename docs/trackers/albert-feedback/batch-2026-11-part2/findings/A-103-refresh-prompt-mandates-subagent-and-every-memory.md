# A-103 — `onboarding(refresh_prompt=true)` prescribes a subagent and a read of every memory for a ~30-line file

- **Kind:** friction
- **Severity:** low
- **Surface:** `onboarding(refresh_prompt=true)` instructions
- **Date:** 2026-11-16
- **Build:** afac1bb72

**Did:** After `workspace(activate)` reported `system_prompt_stale` (v32 -> v34), called
`onboarding(refresh_prompt=true)` in a private project with 39 memory topics.

**Expected:** A lightweight refresh, as the response itself calls it, scaled to the work.

**Got:** "Spawn a general-purpose subagent with model=sonnet to regenerate the system prompt",
and the refresh prompt lists one `memory(action="read")` per topic, all 39. Most topics in this
project are dated session close-outs that never feed the Entry Points / Key Abstractions /
Search Tips sections. In a setup where each subagent launch needs the user's explicit approval,
the prescribed path is blocked; the agent did the refresh inline from the old prompt plus 3
relevant memories instead.

**Repro:** 1/1. Any project with a stale prompt version and many dated memories.

**Evidence:** none saved in raw/.

**Cost:** a decision detour; following the instruction literally would cost a subagent plus 39
memory reads (one of them returned 116 lines).

**Known?** no open issue found in a quick search.

**Idea:** Offer the inline path when the old prompt exists (keep its project sections, refresh
only the template parts), and list only memories likely to contribute (overview, architecture,
conventions, gotchas) instead of every topic.

**Note (worked well):** the version stamp moved to 34 only after the new file was written and
the project was re-activated; it was still 32 right after the refresh call.
