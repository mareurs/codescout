---
kind: entry
status: current
title: Every session of this checkout reads CLAUDE.md, at start; another harness reads AGENTS.md, which points to it
anchors:
- CLAUDE.md#IRON LAW — build for the agent sha256:04ecc99a2475f8e58e27043ec304c5008603caa32bb2dccd7dcc8b832412a658
- CLAUDE.md#What belongs in this file sha256:62d537f553947412c68e9b324f4a38fa2348358e34a45f9184d39212240a4059
- CLAUDE.md#Development Commands sha256:29000e2cae8336e2893a3601bafd79ca32968c62306aff53669d2e780414b88f
- CLAUDE.md#Git Workflow sha256:3e82e970b4d2c94136db9f1f32cf763a42ab3fb868a37eb607876b340079e075
- CLAUDE.md#Prompt Surface Consistency sha256:01f38527a00a8034f63caacf01297fa2e60bbdaf8648926c37c16c1bffccf155
- AGENTS.md sha256:90a055ebeba4f862d6a3980df8b0a3fc42efe5f10bbc688c73c673085ec42c57
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: every session of this checkout
ships: this-repo
status_since: 2026-12-13
---

**When:** the harness loads `CLAUDE.md` into the context at session start (Claude Code shows it as the project instructions). `AGENTS.md` (1.4 KB) tells a harness that reads `AGENTS.md` to read `CLAUDE.md` first (`AGENTS.md`). No codescout code sends either file.
**Fed by:** the operator and sessions that edit the file; sections that other texts cite by name (scripts and docs cite `CLAUDE.md` sections: `## Development Commands`, `## Git Workflow`, `## Prompt Surface Consistency`). `src/prompts/README.md` says that `CLAUDE.md` carries only a one-line pointer to the prompt-surface rules.
**Holds / Must not hold:** holds the Iron Law for agents, the gate command, the commit rules and one-line pointers to `docs/conventions/`. Must not hold a measurement, an incident or a derivation: a line stays only if a session that never opens another doc would act wrongly without it (`## What belongs in this file`). Must name no retired tool (`prompts::tests::claude_md_contains_no_deprecated_tool_names`) and no flag that `codescout onboard` does not accept (`server::tests::no_prompt_surface_names_a_removed_onboarding_parameter`).
