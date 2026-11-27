---
kind: entry
status: not-a-friction
title: foreign-index guard attributes my own test file to session 'x' and refuses the pathspec commit
closed: 2026-11-27
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-11-27 inbox -> not-a-friction codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-11-27
tool: run_command
---

git commit -- src/tools/config/tests.rs was refused: captures content another session wrote, staged by x, NOT LIVE. The 58 added lines are one test this session wrote and formatted. The hook's own remedy (git reset -q -- path, then git add -- path) did not clear it in three attempts. CLAUDE_CODE_SESSION_ID was 9e5f6732-9d0f-44f4-b520-802d438dc2c4, not x. Unverified cause: an earlier live hook run of mine used a fake session_id x. Workaround: committed the other files; the test stays staged.

## Evidence (auto)

- row 471774 · edit_file · edit_stale_match · 2026-11-26 19:19:21.029 · old_string not found in src/tools/core/guide_emit.rs. Nearest content at lines 110-111: block below; do not re-call get_guide(\"{topic}\")." ), — hint: No exact or whitespace-normalized match. Copy th
- row 471669 · edit_code · - · 2026-11-26 19:16:05.866 · at_line 300 matched none of the 2 symbols named "GuideLedger/caller_is_subagent": GuideLedger/caller_is_subagent @ 134-134, impl GuideLedger/caller_is_subagent @ 329-331 — hint: Pass a line inside one
- row 471665 · edit_file · il2_structural_edit · 2026-11-26 19:16:04.033 · edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: edit_code(symbol, path, action='replace', body=...) — replaces the symbol body via LSP — or, to change only 
- row 471659 · edit_file · il2_structural_edit · 2026-11-26 19:15:51.686 · edit[3]: edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: Batch aborted — structural edits at index(es) [3] must use edit_code. Edits that would have applied

## Closed

Not reproduced. .git/session-stage-log holds no row owned by x now, and the entry itself names a hand-run hook with a fake session_id x as the unverified cause. The guard text and stage-log script show that a re-add of identical content records nothing, and that git reset -q then git add asks the record again. No code defect shown. I read the scripts; I did not run tests/hooks-discrimination.sh.
