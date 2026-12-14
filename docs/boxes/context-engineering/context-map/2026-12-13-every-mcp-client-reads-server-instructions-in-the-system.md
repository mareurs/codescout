---
kind: entry
status: current
title: Every MCP client reads server_instructions, in the system prompt of every request
anchors:
- src/prompts/mod.rs#SERVER_INSTRUCTIONS sha256:b6d4df8f485b5abe75cffc355a8aaa08416a7142618b716fe1c1db10c6e90af2
- src/prompts/mod.rs#build_server_instructions sha256:1bb76e6dd88c493909e32dac0ff48ec8eb40eb5606093621517ae8b710c2af5c
- src/prompts/source.md sha256:a4e7b267c9faac094d000d393e83f766f024a04457a442b414f1089461c4a6d2
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 current confirmed codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: every MCP client
ships: all
status_since: 2026-12-13
---

**When:** the server builds the string at start (`src/server.rs`, `CodeScoutServer::from_parts_with_env`) and rebuilds it after `activate_project` (`src/server.rs`, `refresh_instructions`). The client reads it from `get_info` (`src/server.rs`) in the `initialize` exchange, puts it in the system prompt and re-sends it on every request, so it survives a compaction (`src/prompts/mod.rs`). A rebuild reaches a client when that client next initializes.
**Fed by:** the `server_instructions` slice of `src/prompts/source.md`, assembled at build time: a `<!-- @box -->` segment takes its text from `docs/boxes/context-engineering/composition/files/<entry-key>/<segment>.md` (`build.rs`, `src/markdown/prompt_assembly.rs`), and the `@seg` marker lines are stripped, cut out at build time into `SERVER_INSTRUCTIONS` (`src/prompts/mod.rs`); the persistent segments of `## Project Status` (`src/prompts/mod.rs`, `persistent_status_segments`); `--only-tool` and `--exclude-tool`, which cut each unit that names a withheld tool (`src/prompts/withhold.rs`).
**Holds / Must not hold:** holds the Iron Laws, the search and edit quickref and the pointers to `get_guide`. Must not make the whole field longer than 2048 characters (`CLIENT_INSTRUCTIONS_CHAR_LIMIT`, `src/prompts/mod.rs`; the build holds back `CHANNEL_SAFETY_MARGIN`, 48 characters): the static slice is never cut, so what overflows is the dynamic status. Must not name a tool that the server does not serve.

## Reaffirmed

2026-12-13: 2026-12-13: Anchored at the whole `src/prompts/source.md`, because `SERVER_INSTRUCTIONS` is an `include_str!` const whose anchor hashes only the macro call, and the slice preamble sits under no heading.

2026-12-13: re-hashed: @seg markers added, text unchanged

2026-12-13: Re-read after the 25 fragment segments moved into the box (Task 8, byte-neutral, every shipped surface diffed equal): the whole-file hash changed because 16 segment bodies of source.md are now `<!-- @box -->`; the server_instructions text is unchanged, Fed by now names the assembly.
