---
kind: entry
status: duplicate
title: 'edit_file edits[] refused an item that held old_string, with ''edit[0]: old_string is required'''
closed: 2026-12-13
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 inbox -> duplicate codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
session: 38ed83f7-5955-40ee-8f5d-796e0e9241e6
severity: low
status_since: 2026-12-13
tool: edit_file
---

**What happened (2026-12-13, session 38ed83f7):** an `edit_file` call on `docs/boxes/context-engineering/claude-patterns/scripts/tests/test_snapshot.py` with `edits: [{"new_string": "<test>\n\n\ndef test_whitespace…", "old_string": "def test_whitespace_differences_do_not_break_a_match(tmp_path, monkeypatch, capsys):"}]` answered `{"ok":false,"error":"edit[0]: old_string is required"}`. The same edit as top-level `old_string` / `new_string` landed at once. An earlier `edits[]` call on the same file, whose item also carried `occurrence: 1`, was accepted.

**Cost:** one failed call and one retry; the first refusal read as "you forgot the field" when the field was there.

**Not verified:** the cause. [[2026-11-28-edit-file-edits-arrives-as-a-string-whose-first-key-lost-its]] records an `edits` argument that arrived as a string whose first key lost its quote, which may be the same failure.

## Closed

Duplicate of [[2026-11-28-edit-file-edits-arrives-as-a-string-whose-first-key-lost-its]]: the failing item began with "new_string", the first-key case that entry measured (33 of 37 refusals). One more instance on 2026-12-13, session 38ed83f7, on test_snapshot.py.
