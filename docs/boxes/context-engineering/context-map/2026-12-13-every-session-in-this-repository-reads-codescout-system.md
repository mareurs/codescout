---
kind: entry
status: current
title: Every session in this repository reads .codescout/system-prompt.md, in the project status of its instructions
anchors:
- '.codescout/system-prompt.md sha256:a92da99702f248dd76e62f4390e44958d6c39f7159487f19aeb9788081dfea9b'
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-23 current confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
reader: every session of the project
ships: this-repo
status_since: 2026-12-23
---

**When:** at activation and at server start: `project_status` reads `<root>/.codescout/system-prompt.md` (`src/agent/mod.rs`, `read_system_prompt_file`) and the status block carries it as the `UserAuthored` segment (`src/prompts/mod.rs`). It rides the `initialize.instructions` when it fits; when it does not, it arrives whole in the first tool response ([[2026-12-13-every-mcp-client-reads-the-project-status-in-the]]).
**Fed by:** the text of the file, written by the operator. The server reads only a regular file of at most `MAX_SYSTEM_PROMPT_FILE_BYTES` (256 KiB, `src/agent/mod.rs`); a link, a FIFO, a directory or an oversized file is logged and the fallback `default_prompt` is used, the `system_prompt` of `.codescout/project.toml` when it has one.
**Holds / Must not hold:** holds only rules of the user for this repository, in their words (`src/prompts/source.md`, § Ask the user). Must not name a retired tool or call form (`prompt_surfaces_reference_only_real_tools` and `reader_docs_contain_no_retired_call_forms` read it). Must stay short: every byte competes with the 2048-character instructions channel, and the segment is the one the server keeps over a memories list.

## Reaffirmed

2026-12-23: Re-read after F-5 Option A update in `.codescout/system-prompt.md` (24c33dd32): holds repository-specific user rules within budget and names no retired call forms.
