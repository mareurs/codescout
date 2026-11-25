---
kind: entry
status: inbox
title: 'fmt-mine.sh in format mode refuses a linked worktree that one plan wrote to alone: its files are UNKNOWN, and there is no way past it for a subagent'
created: 2026-11-21
entry_kind: friction
friction_kind: gate-too-strict
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: low
status_since: 2026-11-21
tool: run_command
---

**Reported, not reproduced.** Three implementer subagents of the box templates plan (session 150acfa9, 2026-11-21: Task 3, Task 4, and the final fix wave) each reported that `./bundled/fmt-mine.sh` refused to run in the linked worktree and listed the changed files as UNKNOWN. The Task 4 implementer also reported that it timed out once. Each ran the narrow `rustfmt --edition 2021 <files>` command that the refusal prints, and the commit hook's `rustfmt --check` passed. I did not reproduce the refusal: the worktree was removed when the plan ended, so the cause below is open.

**Observed by me.** `./scripts/gate.sh` ran its fmt lane in that same worktree on every run and it passed (`FMT=0`, `FMT_STATE=passed`), so the check form works there and only the format form refused.

**Read in the script.** `UNKNOWN` is a designed state of `bundled/fmt-mine.sh`: its refusal text says it describes coverage, 'cannot tell who owns these bytes'. The script has no `--force`; the only way past is `--exclusive-checkout <absolute Git root>`, which the text calls operator-declared. So a subagent cannot get past the refusal and must hand-type the narrow rustfmt form.

**Cost.** One hand-typed rustfmt command per implementer that met the refusal (three reported it; I did not count the calls); no wrong result, no lost work.

**Open question.** Why were the files UNKNOWN in a worktree that only this plan wrote to? I did not read how the provenance is recorded for a write made through a subagent's codescout tools. If the answer is that it records the session of the writer and a subagent has none the script can place, a plan-owned worktree could be declared exclusive by its controller instead of by the operator.
