---
kind: entry
status: inbox
title: 'box add then edit_file on the same entry: flush refuses with ''stuck'' and the entry needs a hand commit'
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
session: 5096a360-12a5-4ffd-b225-3ed00704000f
severity: low
status_since: 2026-12-14
tool: edit_file
---

**What happened (2026-12-14):** `codescout box runtime/residuals add` filed an entry and answered `pending: committed at the end of the turn (codescout box flush)`. I then fixed one sentence of the entry with `edit_file`. `codescout box flush` answered `stuck: <path>: the working file changed after its last record; commit <path> by hand to settle it`. The cs-hint of the edit hook also warned that the file "has uncommitted changes that no edit through this hook accounts for", although the edit was mine and went through `edit_file`.

**Cost:** 5 calls to settle it: `flush` (stuck), `git add`, `git diff --cached` (name and stat), `git commit -- <path>`, a second `flush` (`dropped the records of 1 paths the working tree already matches`).

**Why it is a trap:** the `add` answer promises a commit at the end of the turn and gives no sign that an edit to the new file breaks that promise. The agent that edits its own new entry is the normal case: it re-reads the text and corrects it.

**Possible fixes (not tried):** `flush` could commit a file whose only change since the record is a write by the same session; or the `add` answer could say "edit before flush with `codescout box <key> edit`", the verb the box already has.


## Evidence (auto)

- row 600784 · read_file · - · 2026-12-14 10:20:57.320 · no headings found in file — hint: The file contains no Markdown headings to navigate
- row 600175 · memory · - · 2026-12-14 10:18:04.838 · `read` with `box` searches box `knowledge/reference` and needs `query` — hint: pass query=…, or list the entries with `codescout box knowledge/reference list` and read one at its path
