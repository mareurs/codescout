---
kind: entry
status: fixed
title: The workspace onboarding instructions send the agent to two headings that the prompt file does not have
closed: 2026-12-26
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-26 open -> landed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-26 landed -> fixed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
severity: med
status_since: 2026-12-26
---

**Symptom:** Step 1 of the instructions that `codescout onboard` returns for a workspace is `read_file(".codescout/tmp/onboarding-prompt.md", headings=["## Phase 0: Embedding Model Selection", "## Phase 1: Semantic Index Check"])`. Neither heading is in that file, so the first step of every workspace onboarding fails.

**Cause:** `c83584893` (2026-12-01) removed both sections from the prompt. `build_workspace_instructions` in `src/prompts/builders.rs` kept naming them, in both of its branches. The test `build_workspace_instructions_claude_contains_parallel_dispatch` asserted the stale text (`contains("Phase 0") || contains("Phase 1")`), so it held the defect in place.

**Found:** 2026-12-26, by reading the workspace flow; confirmed with `git grep`: the two headings occur only in `builders.rs`.

**Fix:** on `feat/onboard-workspace-box`: step 1 asks the user for the yes and commits `.gitignore`, and a test checks that each heading the instructions name is in the prompt.

## Fix provenance

- **SHA:** `f3c55d7e838c3b468ca7fbb9acd0eaa849e85684` (`feat/onboard-workspace-box`)
- **patch-id:** `e89b67dddcf021400e434de6e0ca67b41d0ac083`

## Closed

Step 1 asks for the yes and commits `.gitignore`; it names no heading. The new test failed on the old code.
