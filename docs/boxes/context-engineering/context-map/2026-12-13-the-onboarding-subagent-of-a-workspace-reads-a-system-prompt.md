---
kind: entry
status: current
title: The onboarding subagent of a workspace reads a system prompt draft inside its prompt
anchors:
- src/prompts/builders.rs#build_system_prompt_draft sha256:cd8939bec076609ffc2dbe7504a0b14bdf7b453b4b66f96f5fa196861c98b930
- src/prompts/builders.rs#append_preferences_section sha256:0e9c0c21a87d1054affdf2d056a1da39d0a35cc3786116ae0a823c257d99c46c
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: the onboarding subagent, in a workspace of more than one project
ships: all
status_since: 2026-12-13
---

**When:** `perform_full_onboarding` builds the draft only when the workspace holds more than one project (`gather_per_project_protected`, `src/tools/onboarding.rs`). It appends the draft to the subagent prompt under `## System Prompt Draft` (`src/tools/onboarding.rs`). A single-project onboarding has no draft and no subagent: a test holds that the agent prompt names neither (`src/tools/onboarding.rs`).
**Fed by:** `build_system_prompt_draft(languages, entry_points, root, projects, libraries)` (`src/prompts/builders.rs`): the entry points, search tips for each language and each project, language patterns, and placeholders such as `[fill in good query examples during onboarding]` that the subagent fills in. `append_preferences_section` adds the stored preferences.
**Holds / Must not hold:** holds a draft of the project's own system prompt that the subagent completes. `src/prompts/README.md` § Surfaces lists its output as a prompt surface, so it must name only tools and flags that exist (`server::tests::prompt_surfaces_reference_only_real_tools`, `no_prompt_surface_names_a_removed_onboarding_parameter`). Must not carry history.
