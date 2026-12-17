---
kind: entry
status: done
title: 'tracker-hygiene-log: move the flat log into the hygiene box once the skill change is released'
closed: 2026-12-17
created: 2026-11-25
entry_kind: residual
log:
- '2026-11-25 open created codescout:ce0a6936-5650-4ce2-bd20-10d01f955692'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened:** The `tracker-hygiene` skill and the SessionStart hook now write and read the box `hygiene` of claude-plugins (claude-plugins `4258368`, `48238aa`, `cb3e098`). The flat log `docs/trackers/tracker-hygiene-log.md` is still in place, because the skill change is not released.

**What I did:** Nothing on the log yet. After `codescout-companion` is released, move it with the `migrating-trackers` skill: carry the trust table of the sweep `2026-11-25 (second run)` (D1 streak 4, D4 streak 3, D10 streak 1) into the first box `sweep` entry, and each sweep and `HY-N` section as one entry (`sweep` or `meta`). Then remove the `tracker-hygiene-log` row from the writer table of `codescout-companion/skills/migrating-trackers/SKILL.md`, re-run `migrating-trackers.test.sh`, and release again. Check `HY-4` of the log: the sweep recipe's glob crosses into the boxes.

**Worth keeping:** A tracker that a skill writes by path moves in two steps: change the writer to a box first, then move the records. A hook that reads the old file needs a fallback until the records move.

## Closed

Swept 2026-12-17. The move is done in b05cdfa42: docs/trackers has no tracker-hygiene-log.md and docs/boxes/codescout/hygiene holds entries. The tracker-hygiene SKILL.md still names the log in lines 19, 25, 27 and 71 as an existence check; not checked.
