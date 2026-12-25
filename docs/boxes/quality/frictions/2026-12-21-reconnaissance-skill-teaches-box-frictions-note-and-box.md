---
kind: entry
status: inbox
title: reconnaissance skill teaches box frictions note and box recon lessons, verbs a consumer repository's boxes do not have
tags:
- box-skill
created: 2026-12-21
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-12-21 inbox created codescout:e6a6c9f6-3468-4317-b3d1-de4b6b3f56c4'
session: e6a6c9f6-3468-4317-b3d1-de4b6b3f56c4
severity: low
status_since: 2026-12-21
tool: reconnaissance-skill
---

**Observed:** The companion skill `codescout-companion:reconnaissance` (`skills/reconnaissance/SKILL.md` lines 55, 78 and 157, and `references/tool-friction-routing.md`) tells the agent to run `codescout box recon lessons` and to file a tool friction with `codescout box frictions note --title ... --tool ...`. In a consumer repository whose boxes were not made from codescout's own templates both calls fail:

- `codescout box frictions note --help` → `no verb "note" in box "frictions"; core verbs: add check close ...; verbs of the box: none` (2026-11-26); on 2026-12-08 `NOT DONE — box `frictions` holds no collection` (the collection there is `quality/frictions`, a plain worklog with kind `friction` and no `note` verb).
- `codescout box recon lessons` → `NOT DONE — box codescout/recon has no verb "lessons"; its verbs: none` (the recon box there is template worklog v1 with kinds friction, win, residual: no `lesson` kind).

Two failed calls per recon run. The same refusal in codescout's own recon box ([[2026-12-01-typed-area-find-the-recon-skill-names-a-verb-that-this]]) was closed by giving that one box the lesson kind and the verbs; the skill still assumes every repository has them.

**Status at 0.15.0:** still shows. The skill text at claude-plugins `3a91eb93` (2026-12-20) still names both verbs; `note` exists only in a frictions box built from the frictions template (`docs/boxes/quality/frictions/scripts/note.py` here).

**Fix wanted:** the skill checks the box's verbs first (`codescout box <box> help`) and falls back to `add --kind friction` / `list --kind lesson`, or `box new` ships the verbs with the box the skill tells the agent to make.

**Recovery:** made a box with `codescout box new worklog frictions` and used `add`; skipped the lessons read.

Promoted from a consumer repository's frictions box (first filed 2026-11-26, seen again 2026-12-08).

## Now

Read 2026-12-25 in the plugin repository: the skill and its references no longer name `box frictions note`. One verb is left, `SKILL.md:28`, `codescout box recon lessons`, with no word for a recon box that lacks it.

**What is left is small:** the four recon boxes of this machine have the verb now. In an older consumer box it costs one refused call a run, and the agent goes on.

**Not fixed, on purpose:** `references/maintenance.md` asks for both suites of the skill before any change of `SKILL.md`, and their last run cost 46.44 USD. Put this in the next change of the skill that pays for them: "No recon box, or one with no verb `lessons`: go on."
