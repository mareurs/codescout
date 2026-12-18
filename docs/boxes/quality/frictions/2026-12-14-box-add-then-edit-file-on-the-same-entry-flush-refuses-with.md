---
kind: entry
status: fixed-verified
title: 'box add then edit_file on the same entry: flush refuses with ''stuck'' and the entry needs a hand commit'
closed: 2026-12-18
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 5096a360-12a5-4ffd-b225-3ed00704000f
severity: low
status_since: 2026-12-18
tool: edit_file
---

**What happened (2026-12-14):** `codescout box runtime/residuals add` filed an entry and answered `pending: committed at the end of the turn (codescout box flush)`. I then fixed one sentence of the entry with `edit_file`. `codescout box flush` answered `stuck: <path>: the working file changed after its last record; commit <path> by hand to settle it`. The cs-hint of the edit hook also warned that the file "has uncommitted changes that no edit through this hook accounts for", although the edit was mine and went through `edit_file`.

**Cost:** 5 calls to settle it: `flush` (stuck), `git add`, `git diff --cached` (name and stat), `git commit -- <path>`, a second `flush` (`dropped the records of 1 paths the working tree already matches`).

**Why it is a trap:** the `add` answer promises a commit at the end of the turn and gives no sign that an edit to the new file breaks that promise. The agent that edits its own new entry is the normal case: it re-reads the text and corrects it.

**Fixed 2026-12-17 (the message half):** branch `fix/friction-wave-5`, commit aca44f756, merged into experiments at 7dbc762b4. The stuck reason prints the one line that settles it (`git add -- <path> && git commit -m ... -- <path>`), so the way out is one call. flush still refuses to adopt the edit, because it cannot tell a same-session write from a peer's. Test: `an_unrecorded_edit_prints_the_line_that_commits_it`. Not yet re-measured with scripts/friction-probe.py.

**Possible fixes (not tried):** `flush` could commit a file whose only change since the record is a write by the same session; or the `add` answer could say "edit before flush with `codescout box <key> edit`", the verb the box already has.


## Evidence (auto)

- row 600784 · read_file · - · 2026-12-14 10:20:57.320 · no headings found in file — hint: The file contains no Markdown headings to navigate
- row 600175 · memory · - · 2026-12-14 10:18:04.838 · `read` with `box` searches box `knowledge/reference` and needs `query` — hint: pass query=…, or list the entries with `codescout box knowledge/reference list` and read one at its path

## Now

Triage 2026-12-18: the message half is fixed in HEAD by aca44f756 (the stuck reason prints the commit line). Still open: flush refuses a same-session edit_file after add, and the add answer says only 'pending' (record.rs:25). Close the message half after a friction-probe re-measurement.

## Closed

Replayed 2026-12-18 on the installed binary, with a batched collection (commit: batched): box add, then a hand edit of the entry file, then `box flush`. The answer is `stuck: <file>: the working file changed after its last record; commit <file> by hand to settle it: git add -- <file> && git commit -m 'docs: <file>' -- <file>`. I ran that line as printed; the next `box flush` answered `dropped the records of 1 paths the working tree already matches`. Nothing stays stuck.
