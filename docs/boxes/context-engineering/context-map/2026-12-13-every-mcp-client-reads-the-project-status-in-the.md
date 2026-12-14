---
kind: entry
status: current
title: Every MCP client reads the project status, in the instructions and in the first tool response
anchors:
- src/prompts/mod.rs#build_project_status_segments sha256:3e5b187e0b892d053b1184c05e6547b5d0ef2e165906aea691e270cd1a793a45
- src/prompts/mod.rs#build_status_response_block sha256:ebb3244cad7e14a2ef19bbae58f93e1298233115fade7b4c911a9aecc29fdc81
- src/prompts/mod.rs#persistent_status_segments sha256:468cb088f2bb6944788c6732c668db4cbf5b99ae73b3085532f05a626d126da7
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: every MCP client
ships: all
status_since: 2026-12-13
---

**When:** the persistent half rides `initialize.instructions` after the static slice (`src/prompts/mod.rs`; entry on `server_instructions`). The other half rides the first tool response after an activation, once per activation: `post_process` appends it when `status_block_emitted_since_activation` is still false (`src/server.rs`).
**Fed by:** `agent.project_status()` (`src/server.rs`): the project name and path, the worktree banner, memories, the user's own `.codescout/system-prompt.md` text and the generated map. `build_project_status_segments` (`src/prompts/mod.rs`) cuts it into segments with a priority; `persistent_status_segments` keeps the ones that cause a wrong write if lost (`Anchor`, `UserAuthored`, `Map`) and `build_status_response_block` carries the `Substitutable` ones and any segment that did not fit, under the heading `## Project Status (details)`.
**Holds / Must not hold:** holds state the agent cannot read elsewhere at start: which project and which worktree, which memories exist, the user's rules. Must not carry the same segment in both channels (a segment that fits stays persistent only). Must not drop the user's own text without a trim note that says where it went (`trim_note`, `src/prompts/mod.rs`).
