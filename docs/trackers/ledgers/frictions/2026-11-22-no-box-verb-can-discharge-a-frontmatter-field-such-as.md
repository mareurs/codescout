---
kind: entry
status: duplicate
title: 'no box verb can discharge a frontmatter field such as unverified: box edit reads the body only (old_string not found), and doc update refuses unverified as an unknown field, so the way left is patch.extra, which no readme names'
closed: 2026-11-23
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
- '2026-11-23 inbox -> duplicate codescout:85b4e250-2773-4d70-a678-6ed309250f04'
session: e15cfd75-25a3-45d1-a567-17b50775b833
severity: low
status_since: 2026-11-23
tool: box
---

Same request as [[2026-11-23-no-verb-of-the-adr-box-changes-a-field-of-an-entry-edit]], which carries the full text.

## Evidence (auto)

- row 413510 · call:box bugs/edit · - · 2026-11-22 16:23:17.129 · exit code 2: in entry `<project>/docs/trackers/ledgers/bugs/2026-11-22-some-section-verb-refusals-name-a-cause-that-is-false-for.md` of box `bugs`: `old_string` was not found 
- row 413509 · call:box bugs/edit · - · 2026-11-22 16:23:17.032 · exit code 2: in entry `<project>/docs/trackers/ledgers/bugs/2026-11-22-some-section-verb-refusals-name-a-cause-that-is-false-for.md` of box `bugs`: `old_string` was not found 
- row 413502 · call:doc · unknown_enum_value · 2026-11-22 16:23:08.423 · doc(action="update"): unknown field `unverified`, expected one of `status`, `title`, `owners`, `tags`, `topic`, `time_scope`, `extra`, `body`, `body_edits`, `params` — hint: this object declares addit
- row 413490 · call:box bugs/close · - · 2026-11-22 16:22:54.479 · exit code 2: `--text` needs a field and a source: --text FIELD SOURCE (`-` is stdin)
- row 412920 · edit_file · il2_structural_edit · 2026-11-22 16:01:37.265 · edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: edit_code(symbol, path, action='insert', body=..., position=...) — inserts before or after a named symbol — 

## Closed

Duplicate of [[2026-11-23-no-verb-of-the-adr-box-changes-a-field-of-an-entry-edit]], which carries the full text. The fix is `edit` with {"title": …, "fields": {…}} (5f9f63a9e, patch-id 0b20c5c4181c50f1b0549ffc72d3086bb81f8b7e); the entry stays open until the verb is checked in a rebuilt binary.
