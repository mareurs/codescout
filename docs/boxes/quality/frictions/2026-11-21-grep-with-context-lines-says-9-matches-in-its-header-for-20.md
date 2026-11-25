---
kind: entry
status: inbox
title: '`grep` with `context_lines` says `9 matches` in its header for 20 matching lines'
created: 2026-11-21
entry_kind: friction
friction_kind: misleading-output
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: low
status_since: 2026-11-21
tool: grep
---

**Observed 2026-11-21, session 150acfa9 (surface audit).**

**Call:** `grep(pattern="add_argument|stdin|choices|def main|minutes|dup|similar", path=".codescout/scripts/frictions/note.py", context_lines=1)`.

**Result:** the first line was `9 matches`. The file line was `.codescout/scripts/frictions/note.py (20)`. I counted the lines marked with `:` in the output: 20 (lines 3, 6, 11, 44, 161, 173, 184 to 192, 197, 200, 205, 207, 335). The output had 9 blocks separated by `--`. So the header counts the merged context blocks and the file line counts the matching lines.

**Why it misleads:** a reader who takes the header as the count of matches reports 9 where the true number is 20. With `context_lines=0` the two numbers agree, so the error appears only when context is asked.

**Recovery:** none needed for the task. I saw the two numbers disagree and counted by hand.

**Which admission rule:** the call succeeded but the output misled (a wrong count).

**Wanted:** the header says `20 matches in 9 blocks`, or it uses the same unit as the file line.

**Not verified:** the code that prints the header. One call.
