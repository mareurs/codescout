---
kind: entry
status: fixed-verified
title: 'read_file heading= on a box entry file answers ''no headings found'': entries use bold labels, not headings'
closed: 2026-12-15
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-15 inbox -> fixed-verified codescout:83b5217b-1abc-4949-81c7-2d2c5fed9f4c'
session: 5096a360-12a5-4ffd-b225-3ed00704000f
severity: low
status_since: 2026-12-15
tool: read_file
---

**What happened (2026-12-14):** `read_file(path="docs/boxes/codescout/prompt-hamsa/2026-12-13-a-57-...md", heading="## Outcome")` answered `no headings found in file` / `The file contains no Markdown headings to navigate`. The entry marks its parts with bold labels (`**Outcome (2026-12-14, ...):**`, `**Prediction:**`), so no heading exists. I then used `grep -n` and `sed -n 22p` through `run_command`.

**Cost:** 1 failed call and 2 shell calls.

**Why it pulls off the flow:** Iron Law 4 says to read markdown by heading, and a box entry is markdown; the refusal does not say that the file has labelled paragraphs, and `read_file` gave no way to address one.

**Possible fix (not tried):** when a file has no headings, the answer offers the first lines of each bold-labelled paragraph, or says to use `codescout box <key> show <entry> --full`.


## Evidence (auto)

- row 601612 · run_command · - · 2026-12-14 11:24:31.521 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"fields\":{\"ships\":\"$v\"}}" 2>&1 | — hint: Put the body after the command with 

## Closed

Fixed on experiments (merge 58acff528): the refusal names grep plus a line range, and box show --full for an entry.
