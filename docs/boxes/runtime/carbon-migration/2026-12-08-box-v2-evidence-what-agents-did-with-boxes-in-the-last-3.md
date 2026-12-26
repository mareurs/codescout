---
kind: entry
status: done
title: 'Box v2 evidence: what agents did with boxes in the last 3 days (usage.db and files, codescout and report-poc)'
closed: 2026-12-08
created: 2026-12-08
entry_kind: note
log:
- '2026-12-08 open created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
- '2026-12-08 open -> done codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-08
---

**What happened or what I chose:** On 2026-12-08 the operator reopened Box v2 ("no good architecture for boxes: retrieval/index problems, sometimes noise; a box should be cheap to make and easy to maintain; bugs, inbox and the like should be special collections with natural operations; is the partition right?"). Four read-only mining passes (one Opus friction miner, three Haiku miners over `usage.db` and git/files, window 2026-12-05 to 2026-12-08). The numbers below were re-checked by SQL or grep in the main session.

- **Retrieval is free text.** codescout: 77 `find` calls, 0 with `--kind`, `--tag`, `--status` or `--meaning`; 238 `show`->`show` pairs, one session 172 shows. report-poc: 165 `find`, `--kind` 19, `--status` 10, `--tag` 6, `--meaning` 0.
- **Hook traffic is a large share.** `"caller":"hook"` marks 654 of about 1930 `call:box` rows in codescout (34%) and 756 of 1690 in report-poc (45%). About 900 `call:doc` rows per repository are one identical goal-tracker `find` with no session id.
- **Guessed verbs.** report-poc: 32 `lessons` errors on `codescout/recon` (the recon skill names a verb that box lacks), plus `bugs`, `read`, `readme`. codescout: `read`, `readme` on `quality/probes`, whose error says "its verbs: none".
- **Filing errors.** codescout: 10 `add quality/bugs` refusals for a missing required `severity`, each fixed by a retry. report-poc: `severity` and `old_string` sent as keys; `--text` without FIELD.
- **Agent inventions.** (1) `inbox`: a status with `note`/`admit` scripts in `quality/frictions`, copied into the `quality/codex`, `opencode` and `copilot-frictions` readmes. (2) Unwritten body schema: 48 report-poc bug entries carry `**Lane:**`, which the bugs readme does not declare; bug bodies repeat Symptom/Reproduction/Root cause/Fix. (3) `scratch` as a to-do inbox in report-poc: 27 adds in 3 sessions, many "File in bugs/bugs: ...". (4) Repo-specific workflow verbs as box verbs (`client-leak-check`, `merge-dev`). (5) Templates and enums travel by copy: codescout renamed severity `medium` to `med` (8b0360522), report-poc still declares `medium`.
- codescout declares `entry_tags` in 0 readmes; tags there are free text (`probe` on 44 entries).

**Why it matters later:** the evidence base for the Box v2 design. The unit of reuse today is a readme copied from a template, not a type named once; that matches "costly to make, drifts when maintained, verbs not guessable". Agents retrieve by words, not by the kind/tag model.
