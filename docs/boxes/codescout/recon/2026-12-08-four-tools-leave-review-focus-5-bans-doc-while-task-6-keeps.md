---
kind: entry
status: done
title: 'four-tools-leave: Review Focus 5 bans doc( while Task 6 keeps DOOR_RULE notation'
closed: 2026-12-24
created: 2026-12-08
entry_kind: friction
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The plan docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md, Review Focus 5, says no prompt surface names `doc(` and that Task 6 adds it to `DEPRECATED_TOOL_NAMES`. Task 6's own steps keep `DOOR_RULE` in every status block (src/prompts/mod.rs:844), and that rule reads every `doc(action=...)` in a guide or memory as the shell door with the same fields. `doc(action|librarian(action` occurs 399 times in 92 files (src, .codescout/system-prompt.md, docs/manual); src/prompts/guides/librarian.md alone has 18.

**What I did:** Ruling R15 in the SDD ledger: `doc(` does not enter `DEPRECATED_TOOL_NAMES`; the notation stays and `DOOR_RULE` translates it. Task 6 dispatch carries the ruling.

**Worth keeping:** before a plan bans a call form on prompt surfaces, count the form and check whether a live rule (here DOOR_RULE) defines it as notation.

## Closed

The work it describes has ended. One plan review focus. (same plan, ruling R15; landed)
