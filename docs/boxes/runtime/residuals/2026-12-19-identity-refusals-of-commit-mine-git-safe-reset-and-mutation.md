---
kind: entry
status: open
title: Identity refusals of commit-mine, git-safe-reset and mutation-probe name only Claude and Codex, not agy
claimed_by: 9bb52739
created: 2026-12-19
entry_kind: residual
log:
- '2026-12-19 open created codescout:261bdafd-1b36-4487-af3f-4bb115b415a2'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-19
---

**What is left:** an agy session has an identity since bbf181064 and b64000371, but these texts still name only the Claude and Codex variables: `scripts/commit-mine.sh:55`, `scripts/git-safe-reset.sh:81`, `scripts/mutation-probe.sh:151`. The refusal of `scripts/pre-commit-foreign-index.sh` (`classify: no usable session identity`) also leaves out `ANTIGRAVITY_CONVERSATION_ID`.

**Cost if left:** an agy session that gets the refusal is told to run from Claude Code or Codex, which is a wrong fix.

**Before you change them:** tests pinned these texts on 2026-12-07; not checked again.

**Checked 2026-12-19:** read at 4c5b41df3.
