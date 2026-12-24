---
kind: entry
status: done
title: 'box-collections: trackers apply took no reserved-name rule that box new and box migrate apply'
closed: 2026-12-24
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the plan for Task 11 made `codescout trackers apply` write boxes and collections with the same rules as `box new`. The code held no such rule in `trackers`: it checked only `Key::parse`, so `docs/trackers/decisions.md` became a collection named `decisions` and `box = "help"` was accepted. `box new` refuses a reserved key or core verb (`new.rs`, about lines 303-312) and a root-verb name (`check_root_verbs`, about line 792). `box migrate` takes the same set as `reserved_words` (`migrate.rs`, about lines 594-602). The Task 11 reviewer found it (`task-11-fix-round-1.md`, Important 1).

**What I did:** fix round 1 moved the set to one `reserved_words` and gave the `trackers` planner a `reserved` input. `box new` still does not call `reserved_words`: its two checks read `RESERVED_KEYS`, the core verbs and the scripts, because `door_input` has no root to list the root verbs, and a move would change the refusal texts its tests pin.

**Worth keeping:** when a plan says "same rules as X", count the places that hold X's rule before dispatch. Here there were three (`new`, `migrate`, `trackers`), and the third had none.

## Closed

The work it describes has ended. Fix round landed in the reviewed task. (src/cli/boxes/names.rs:216 reserved_words; used at src/cli/boxes/migrate.rs:1123)
