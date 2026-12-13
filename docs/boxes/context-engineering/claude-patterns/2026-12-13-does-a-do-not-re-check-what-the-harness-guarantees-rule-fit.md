---
kind: entry
status: promoted
title: Does a 'do not re-check what the harness guarantees' rule fit a repository whose law is ALWAYS VERIFY?
closed: 2026-12-13
codescout: partial
created: 2026-12-13
entry_kind: question
layer: policy
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:marked_by codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:promoted_to codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> promoted codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: operator
promoted_to: knowledge/horizon/2026-12-13-a-write-answer-says-what-it-checked-so-the-agent-knows-a-re
retrieved: 2026-12-13
source: Claude Code/Read, Skill
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `Read`: "Do NOT re-read a file you just edited to verify — Edit/Write would have errored if the change failed, and the harness tracks file state for you." `Skill`: "If a <command-name> block is already present this turn, the skill is loaded — follow it directly rather than calling again."

**Pattern:** the tool names the check that is wasted, because the harness already makes it. It saves a turn per edit.

**Promoted to:** [[2026-12-13-a-write-answer-says-what-it-checked-so-the-agent-knows-a-re]]

**codescout:** partial. `edit_code` checks its own write: it re-parses the file, rolls back a replace that lost symbols or broke the syntax, and sets `corruption_check: "skipped"` when it could not check (`src/tools/symbol/edit_code.rs:444-667`). So its answer is the verification, and it says when it is not. No codescout response tells the agent that a re-read is not needed; a write such as `create_file` returns `{"status":"ok",…}` only.

## Closed

The operator marked it on 2026-12-13 and it became the idea [[2026-12-13-a-write-answer-says-what-it-checked-so-the-agent-knows-a-re]] in knowledge/horizon.
