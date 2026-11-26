---
kind: entry
status: live
title: Is a claude -p judge config directory the clean channel?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- eval-design
---

**Measures:** **Whether a `claude -p` judge config dir is the clean channel.** Reports, from the dir's files alone: a `CLAUDE.md`, enabled plugins, configured hooks, any `skills/synced/**/SKILL.md` (claude.ai skills synced), and `syncClaudeAiSkills` anything but exactly `false`. A dirty dir is refused, or labelled `judge_channel: dirty: …` under `--allow-dirty-judge`

**Run:** Not a CLI; called by `phase2-score-dp1.py`, `phase1-span-selector.py` and the rule-tell labeller and synthetic scripts. The script stays where it is: `tests/test_phase2_score_dp1.py` loads it by path and `scripts/phase1-span-selector.py` cites it.

**Know before you run it:** **It reads the dir, not the model's input.** The two sync reasons were added 2026-10-16 (bug 2026-09-25): the synced skills were measured inert (412 vs 412 input tokens on Opus 5.5, 457 vs 457 on Sonnet 5), and only because every caller passes `--tools ""`; a caller that enables tools makes them live and this check would still say nothing about it. **Rows recorded before the change say `judge_channel: clean` under the three-condition check**, and their channel (`judge-config-main`) held 8 synced skills; the word is the same, the check is not. A dir that already synced stays dirty after the flag is set until `skills/synced` is removed

**Row source:** [`scripts/phase2-score-dp1.py`](../../../../scripts/phase2-score-dp1.py) (`dirty_reasons`)
