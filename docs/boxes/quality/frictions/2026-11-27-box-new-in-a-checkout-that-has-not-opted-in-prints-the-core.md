---
kind: entry
status: fixed-verified
title: box new in a checkout that has not opted in prints the core help, not the refusal
closed: 2026-11-27
created: 2026-11-27
entry_kind: friction
friction_kind: other
log:
- '2026-11-27 inbox created codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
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

## Closed

Part of the report was a misreading, and part was a real defect; the real part is fixed in f835a5b30.

Reproduced at HEAD behaviour (a temp repo with a private HOME, no `.gitignore` line): `codescout box new issues bugs/bugs --title Bugs` does print a refusal, `NOT DONE — this checkout has not opted in to the derived index, ... commit the line `/.codescout/derived.db*` in `.gitignore`, then repeat the call`, exit 2. So the verb did name the cause. But on the first box call of a session the 20-line core card came first and the refusal was line 22, so an agent that read the top of the answer saw only the help.

Fix: `with_core` now puts a refusal (exit 2, text starting `NOT DONE` or `NOT SHOWN`) first and the card after it. New test `a_refusal_on_the_first_call_comes_before_the_card`; the two tests that asserted card-first on a refusal (`the_evaluation_hands_back_the_root_and_the_reason_without_the_card`, `a_refused_core_verb_leaves_a_row_with_the_reason`) now assert refusal-first. A mutant that makes `is_refusal_text` false fails all three. The lib tests of `cli::boxes` (951) and `cli_box` (291) pass.

Limits: the `--json` form is unchanged (it already carried the refusal in its own key, with the card as `core_card`). The repro ran on the PATH binary 0.15.0, which may be older than HEAD; the new order was checked by tests, not by a live call. The full gate was not re-run.
