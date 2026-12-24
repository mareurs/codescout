---
kind: entry
status: done
title: 'prompt-tests: two binaries built off one tree test an unmerged prompt change with claude -p, no merge and no rb.sh'
closed: 2026-12-24
created: 2026-12-15
entry_kind: win
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** A-68 and A-69 removed served prompt text on `experiments` with only a field baseline, because the proposal-layer arms plant the slice as `CLAUDE.md` and cannot see an MCP-served prompt. The operator asked whether a binary built from a worktree could be tested with `claude -p`. It can: two `cargo build --release` runs in leased slots off one commit (old text restored in one worktree), copied to `~/.cache/codescout-ab/`, and a scenario whose `setup.mcp_config` starts each binary. The harness already had `mcp_config`, mode `trace` and `disallowed_tools`.

**Counterfactual:** without it the only evidence for the removal was a field window that opens at the next release, and a merge that cannot be checked before. A pilot (0.11 USD) also showed the first design was dead: with native tools allowed the agent used `Bash` and `Edit` and never called codescout.

**Worth keeping:** the recipe is in `prompt-engineering/scenarios/ab-laws-a70/README.md`; A-70 is the worked example (60 runs, 4.88 USD, all at the floor: the stimuli were too easy).

## Closed

Its rule is now this lesson, which every scout reads.

Evidence: [[2026-12-24-prompt-tests-run-one-pilot-of-the-arm-that-should-fail]]
