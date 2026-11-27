---
kind: entry
status: inbox
title: box new in a checkout that has not opted in prints the core help, not the refusal
created: 2026-11-27
entry_kind: friction
friction_kind: other
log:
- '2026-11-27 inbox created codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
session: 8be1f019-5144-4ade-800f-60c84abd9d46
severity: low
status_since: 2026-11-27
tool: codescout box new
---

**What happened:** In a repo whose committed .gitignore lacks `/.codescout/derived.db*`, `codescout box new issues bugs/bugs --title Bugs` (and `box new issues bugs`) printed the core verb help and created nothing. It named no cause. The same call in a repo with the line created the box. A `doc` write in the same repo is refused with the line to commit.

**Cost:** I read the help as "new is not a verb" and told the user so. That was wrong. It cost extra calls and a false statement before a probe showed the cause.

**Repro:** `git init`, one commit, then `codescout box new issues bugs/bugs --title Bugs` with a private HOME and LIBRARIAN_DB. Add the line to .gitignore, commit, repeat.

**Expected:** the one-line refusal that `doc` writes give: what, why, where instead.

## Evidence (auto)

- row 484316 · run_command · - · 2026-11-27 19:36:55.020 · the heredoc `<<EOF` is unquoted, so the shell runs backticks and expands `$` in its body before codescout reads it — hint: Put the body after the command with a quoted delimiter, and keep the JSON in 
