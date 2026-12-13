---
kind: entry
status: open
title: When the server drops unknown keys, the agent is told to check the echo
codescout: partial
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: Claude Code/RemoteTrigger
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** "The server drops keys it does not know, inside filter too, so check that the response shows the filter. If what the user wants cannot be expressed, tell them rather than sending a wider request."

**Pattern:** verify by echo. A silent drop widens the request; reading it back catches that.

**codescout:** partial, and the silent case was shown. On 2026-12-13 `tree(path=…, limit=2, bogus_key=1)` and `get_guide(bogus_key=1)` both ran with no notice, though `get_guide` declares `"additionalProperties": false` (`src/tools/guide.rs:130`). Known aliases are corrected with a one-line notice (`correction_notice`, `src/tools/core/param_alias.rs:108`), some native keys are refused by name (`grep` `output_mode`, `run_command` `timeout`), and the librarian `doc` refuses an unknown key by name (`src/librarian/tools/augment.rs:7`). Filed as [[2026-12-13-an-mcp-tool-call-with-an-argument-the-tool-does-not-have]].
