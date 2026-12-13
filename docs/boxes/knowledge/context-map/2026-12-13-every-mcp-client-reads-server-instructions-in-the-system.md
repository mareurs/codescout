---
kind: entry
status: current
title: Every MCP client reads server_instructions, in the system prompt of every request
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
reader: every MCP client
status_since: 2026-12-13
anchors:
- src/prompts/mod.rs#SERVER_INSTRUCTIONS sha256:b6d4df8f485b5abe75cffc355a8aaa08416a7142618b716fe1c1db10c6e90af2
- src/prompts/mod.rs#build_server_instructions sha256:1bb76e6dd88c493909e32dac0ff48ec8eb40eb5606093621517ae8b710c2af5c
- src/prompts/source.md#Iron Laws (never X, do Y) sha256:64e48b359e99cef4d152e7cfd70c94c90520f176321c55fa24f498c0354a45ed
- src/prompts/source.md#Search/Edit decision quickref sha256:de8713b7f147f6a95ce1d1a9bc8a5cf7fde6c290f5e0ab55a7741e0dfdb421c0
- src/prompts/source.md#Deeper guidance sha256:97fa7a419753e12ab87f95a8e2d3ef0def5ba9d190f51b59fdd1463926225487
---

**When:** the server builds the string at start (`src/server.rs:433`, `CodeScoutServer::from_parts_with_env`) and again after `activate_project` (`src/server.rs:1527`, `refresh_instructions`). It rides `initialize.instructions`, which the client puts in the system prompt and re-sends on every request, so it survives a compaction (`src/prompts/mod.rs:262-270`).
**Fed by:** the `server_instructions` slice of `src/prompts/source.md` (lines 1-31), cut out at build time into `SERVER_INSTRUCTIONS` (`src/prompts/mod.rs:14-15`); the persistent segments of `## Project Status` (`src/prompts/mod.rs:43-59`, `persistent_status_segments` at `:284`); `--only-tool` and `--exclude-tool`, which cut each unit that names a withheld tool (`src/prompts/withhold.rs`).
**Holds / Must not hold:** holds the Iron Laws, the search and edit quickref and the pointers to `get_guide`. Must not make the whole field longer than 2048 characters (`CLIENT_INSTRUCTIONS_CHAR_LIMIT`, `src/prompts/mod.rs:25`): the static slice is never cut, so what overflows is the dynamic status. Must not name a tool that the server does not serve.
