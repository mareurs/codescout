---
kind: entry
status: fixed
title: The onboarding prompt asks the user five times, and onboarding gives it to a subagent that cannot ask
anchors:
- src/prompts/builders.rs sha256:c9513f2ebe3691b0506a05105fb8cfc75c9f9374a353aca4aed1f2f8ae4704df
- src/prompts/source.md sha256:50d7f4ba7c764f0adcabb045c1554d9cd74048cfa3e37e6a5f84a391e7fd5b59
closed: 2026-12-03
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-01 open -> landed codescout:anonymous'
- '2026-12-03 landed -> fixed codescout:648b7f33-a105-4903-aafc-63966f8241ed'
severity: medium
status_since: 2026-12-03
---

**Summary:** `onboarding()` tells the main agent to spawn a subagent and "Do not read the prompt yourself". The prompt the subagent reads asks the user five times and waits. A subagent cannot ask the user, so each choice is skipped or invented.

**Symptom (verbatim, HEAD f52d89b11):** `src/prompts/builders.rs:574` "Spawn a general-purpose subagent with model=sonnet ... Do not read the prompt yourself." `src/prompts/source.md` onboarding slice: Phase 0 "Present this to the user" and "Wait for the user's response"; Phase 1 "Wait for the user's choice before proceeding"; Protected Memories "Wait for user approval"; Rule 6 "Confirm with the user"; Refresh CLAUDE.md "Ask the user once ... Apply? [y/N]".

**Reproduction:** read both texts, or run `onboarding({})` in a fresh repository and read `.codescout/tmp/onboarding-prompt.md` (31,606 bytes).

**Root cause:** the slice was written for the agent that talks to the user. Delegation to a subagent was added later (spec `2026-03-26-onboarding-subagent-delegation-design.md`) and the questions stayed in the delegated text.

**Evidence:** the text is verified. What a subagent does at each wait was NOT measured. One headless run (2026-12-01, Sonnet 5.5, agent and user both absent by prompt) took the repository name and skipped the menu and the CLAUDE.md step.

**Fix:** not done. Put each question that needs the user in the response to the main agent (as `repo_name` already does), or make it a default the response reports.

**Resume:** part of the onboarding refactor.

## Fix provenance

- **SHA:** `e357e79ca751b89d4e1ec7af222372b6bffbce94` (`experiments`)
- **patch-id:** `f171ee1e77e28ff157d21ca84b3e17d0c0098f8b`

## Closed

Fixed in `e357e79ca`; the text was later rewritten by the two-memory refactor, where the agent that talks to the user runs the single-project prompt and asks once. Checked 2026-12-03 by reading `src/prompts/source.md`; no live onboarding run.
