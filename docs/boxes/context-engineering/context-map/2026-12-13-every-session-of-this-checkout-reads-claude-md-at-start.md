---
kind: entry
status: current
title: Every session of this checkout reads CLAUDE.md, at start; another harness reads AGENTS.md, which points to it
anchors:
- CLAUDE.md#IRON LAW — build for the agent sha256:5618b3b016b5247519e58702584d7c36d5d5f43b47d549f2ea7405fce86097f5
- CLAUDE.md#What belongs in this file sha256:68ec6c547fb7ce6d70b86c5554d1c89feba49f7218b4c0dd1a99ebb8611e482d
- CLAUDE.md#Development Commands sha256:29000e2cae8336e2893a3601bafd79ca32968c62306aff53669d2e780414b88f
- CLAUDE.md#Git Workflow sha256:8b863ed93ea15bf797985c8fcdfa864eb35af9a18f5b5bd65db472a7b3c5f483
- CLAUDE.md#Prompt Surface Consistency sha256:af519f499d2b909d8d2c83ad907cb15195593e8f9b48e2dfb06004c422867193
- AGENTS.md sha256:90a055ebeba4f862d6a3980df8b0a3fc42efe5f10bbc688c73c673085ec42c57
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-14 current confirmed codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: every session of this checkout
ships: this-repo
status_since: 2026-12-14
---

**When:** the harness loads `CLAUDE.md` into the context at session start (Claude Code shows it as the project instructions). `AGENTS.md` (1.4 KB) tells a harness that reads `AGENTS.md` to read `CLAUDE.md` first (`AGENTS.md`). No codescout code sends either file.
**Fed by:** the operator and sessions that edit the file; sections that other texts cite by name (scripts and docs cite `CLAUDE.md` sections: `## Development Commands`, `## Git Workflow`, `## Prompt Surface Consistency`). `src/prompts/README.md` says that `CLAUDE.md` carries only a one-line pointer to the prompt-surface rules.
**Holds / Must not hold:** holds the Iron Law for agents, the gate command, the commit rules and one-line pointers to `docs/conventions/`. Must not hold a measurement, an incident or a derivation: a line stays only if a session that never opens another doc would act wrongly without it (`## What belongs in this file`). Must name no retired tool (`prompts::tests::claude_md_contains_no_deprecated_tool_names`) and no flag that `codescout onboard` does not accept (`server::tests::no_prompt_surface_names_a_removed_onboarding_parameter`).

## Reaffirmed

2026-12-14: CLAUDE.md changed by audit A-63 (Companion Plugin section folded into Docs, PROBES bullet folded into Testing Discipline, What belongs in this file shortened) and by the friction rule in the Iron Law. The entry still holds: the file is read at session start, it holds the Iron Law, the gate command and the commit rules, and the sections that other texts cite by name (Development Commands, Git Workflow, Prompt Surface Consistency) still exist.
