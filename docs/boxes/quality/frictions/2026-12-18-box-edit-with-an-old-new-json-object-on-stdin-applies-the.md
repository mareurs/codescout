---
kind: entry
status: inbox
title: 'box edit with an {old,new} JSON object on stdin applies the edit but prints ''note: ignored -'', so the agent retries and the retry fails as old_string not found'
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:a3816803-61c6-47ad-b109-75384b97dbbc'
session: a3816803-61c6-47ad-b109-75384b97dbbc
severity: low
status_since: 2026-12-18
tool: box
---

## Evidence (auto)

- row 636745 · call:box runtime/residuals/close · - · 2026-12-18 06:40:01.380 · exit code 2: `--text` needs a field and a source: --text FIELD SOURCE (`-` is stdin)

## Now

Fixed in 56acc0d49: edit <entry> - with no other change prints 'note: read `-` as the JSON object on stdin'; checked with the released binary on 2026-12-18. fixed-verified waits on scripts/friction-probe.py.
