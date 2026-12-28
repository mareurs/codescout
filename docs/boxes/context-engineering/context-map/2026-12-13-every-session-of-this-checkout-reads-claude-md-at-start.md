---
kind: entry
status: current
title: Every session of this checkout reads CLAUDE.md, at start; another harness reads AGENTS.md, which points to it
anchors:
- CLAUDE.md#IRON LAW — build for the agent sha256:6381f7ea13549da33693bb5eadfcf608d91e2b6c239adb62114dd9632e04d662
- CLAUDE.md#What belongs in this file sha256:62c723c9a211fff76b688739c550c2b677a86394327c7017719c5b1ed7d7705f
- CLAUDE.md#Development Commands sha256:e2fb3a457b0ee3561904dfc6ab25f4c2f5b43f30793b881bbf01ca7cf25eafad
- CLAUDE.md#Git Workflow sha256:663bdbb7e111790b1208a569c53d26bb86bb46c699408c6cf663e5e650ab9cf6
- CLAUDE.md#Read before sha256:0f262cd93697a44c8933af3028bfda1d8e509da3ad7d6948c04fc387e91c9400
- AGENTS.md sha256:90a055ebeba4f862d6a3980df8b0a3fc42efe5f10bbc688c73c673085ec42c57
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-14 current confirmed codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-23 current confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-28 current confirmed codescout:f107b58b-4936-41db-8729-b751fdff8f1e'
reader: every session of this checkout
ships: this-repo
status_since: 2026-12-28
---

**When:** the harness loads `CLAUDE.md` into the context at session start (Claude Code shows it as the project instructions). `AGENTS.md` (1.4 KB) tells a harness that reads `AGENTS.md` to read `CLAUDE.md` first (`AGENTS.md`). No codescout code sends either file.
**Fed by:** the operator and sessions that edit the file; sections that other texts cite by name (scripts and docs cite `CLAUDE.md` sections: `## Development Commands`, `## Git Workflow`, and the bold names of `## Read before`). `src/prompts/README.md` says that `CLAUDE.md` carries only a one-line pointer to the prompt-surface rules.
**Holds / Must not hold:** holds the Iron Law for agents, the gate command, the commit rules and one-line pointers to `docs/conventions/`. Must not hold a measurement, an incident or a derivation: a line stays only if a session that never opens another doc would act wrongly without it (`## What belongs in this file`). Must name no retired tool (`prompts::tests::claude_md_contains_no_deprecated_tool_names`) and no flag that `codescout onboard` does not accept (`server::tests::no_prompt_surface_names_a_removed_onboarding_parameter`).

## Reaffirmed

2026-12-14: CLAUDE.md changed by audit A-63 (Companion Plugin section folded into Docs, PROBES bullet folded into Testing Discipline, What belongs in this file shortened) and by the friction rule in the Iron Law. The entry still holds: the file is read at session start, it holds the Iron Law, the gate command and the commit rules, and the sections that other texts cite by name (Development Commands, Git Workflow, Prompt Surface Consistency) still exist.

2026-12-23: Re-read after F-5 Option A update (24c33dd32, friction filing via `codescout box scratch add --kind friction`), single gate test lane (`2b196ea73`), and `9fbe95e99` Decision Conflicts trim: section structure and invariants hold.

2026-12-28: 2026-12-28: the pointer sections are one list, `## Read before`, whose bold names are the names other texts cite. The box search before a change and the friction rule left the file: the session-start text of codescout-companion gives both. 5811 bytes, budget 5900.
