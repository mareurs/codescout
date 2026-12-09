---
kind: entry
status: fixed-verified
title: onboarding on an onboarded project prints 5.8 KB and lists the memory topics twice
closed: 2026-12-08
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-08 inbox -> fixed-verified codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
session: 648b7f33-a105-4903-aafc-63966f8241ed
severity: low
status_since: 2026-12-08
tool: onboarding
---

**What happened:** `onboarding({})` in an onboarded project printed 5.8 KB (usage row 2026-12-01 10:38:30; 10.3 KB on 2026-11-18). The 64 shared memory topics appear twice: once as the project list, and once as "Per-project memories ... codescout:", the same list. Companion SessionStart names the memories too.

**What I did:** ignored it.

**Worth keeping:** the answer to "are you onboarded" needs one line. Known neighbour: [[2026-11-26-injected-context-repeats-itself-memory-list-twice-custom]].

## Evidence (auto)

- row 519888 · symbols · path_not_found · 2026-12-01 10:38:31.244 · path not found: <project>/src/tools/onboarding — hint: Use tree to explore the directory structure, or symbols(path) to list symbols in a file or directory. Nearest existing d
- row 519884 · call:box recon/lessons · - · 2026-12-01 10:38:29.611 · exit code 2: box codescout/recon has no verb "lessons"; its verbs: none

## Closed

Verified 2026-12-08 by running the call: onboarding() on this onboarded project returned one line ("Already onboarded. Where to look: ... memory(action="list") lists the memories"), not 5.8 KB. The fixing commit was not identified. Reopen with the failing output if it returns.
