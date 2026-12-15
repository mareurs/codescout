---
kind: entry
status: fixed-verified
title: box reaffirm after editing an anchored file refuses until the file is committed, and the refusal does not say commit first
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
tool: box
---

**KNOWN (same family):** [[2026-11-23-changing-an-anchored-file-takes-two-box-verbs-that-nothing]]. New here: the words of the refusal.

**What happened (2026-12-14):** I trimmed four fragment text files anchored by four composition entries, then ran `codescout box context-engineering/composition reaffirm <entry> --text reason -` for each. Each answered `NOT DONE — anchor <path>: the file differs from HEAD (staged or unstaged changes)` and `fix the target, or replace the stored anchors with those the entry should keep: ... reaffirm <entry> --anchor <target>`. The fix was to commit the text files first, then reaffirm, then commit the entries.

**Cost:** 4 failed calls (one per entry), then a commit, then 4 calls again.

**Why it pulls off the flow:** the hint offers `--anchor` (replace the anchors), which is the wrong road here; it never says that the anchored file must be committed first. The natural order for an agent is edit, reaffirm, commit.

**Possible fix (not tried):** name the cause in the hint: "commit the anchored file, then run reaffirm again".


## Evidence (auto)

- row 601612 · run_command · - · 2026-12-14 11:24:31.521 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"fields\":{\"ships\":\"$v\"}}" 2>&1 | — hint: Put the body after the command with 

## Closed

Fixed on experiments (merge 181c88268): the hint of a stored anchor leads with committing the target and repeating the call; --anchor stays for a target that is gone. The message itself already said commit it first, so the filing was half right.
