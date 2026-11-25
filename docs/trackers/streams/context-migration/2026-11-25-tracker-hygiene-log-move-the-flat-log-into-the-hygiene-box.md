---
kind: entry
status: open
title: 'tracker-hygiene-log: move the flat log into the hygiene box once the skill change is released'
created: 2026-11-25
entry_kind: residual
log:
- '2026-11-25 open created codescout:ce0a6936-5650-4ce2-bd20-10d01f955692'
status_since: 2026-11-25
---

**What happened:** The `tracker-hygiene` skill and the SessionStart hook now write and read the box `hygiene` of claude-plugins (claude-plugins `4258368`, `48238aa`, `cb3e098`). The flat log `docs/trackers/tracker-hygiene-log.md` is still in place, because the skill change is not released.

**What I did:** Nothing on the log yet. After `codescout-companion` is released, move it with the `migrating-trackers` skill: carry the trust table of the sweep `2026-11-25 (second run)` (D1 streak 4, D4 streak 3, D10 streak 1) into the first box `sweep` entry, and each sweep and `HY-N` section as one entry (`sweep` or `meta`). Then remove the `tracker-hygiene-log` row from the writer table of `codescout-companion/skills/migrating-trackers/SKILL.md`, re-run `migrating-trackers.test.sh`, and release again. Check `HY-4` of the log: the sweep recipe's glob crosses into the boxes.

**Worth keeping:** A tracker that a skill writes by path moves in two steps: change the writer to a box first, then move the records. A hook that reads the old file needs a fallback until the records move.
