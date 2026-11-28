---
kind: entry
status: dropped
title: '`create(augment={...})` Dropping `entry_collection` — FIXED, kept for the shape'
anchors:
- src/librarian/tools/create.rs sha256:7567d6bfca291bd34fa617b54a7c8e8a86414f5cff70b043e6b1f7db60caa342
closed: 2026-11-26
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force -> dropped codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
status_since: 2026-11-26
---

RESOLVED 2026-09-03. `codescout call doc '{"action":"create","augment":{…},…}'` accepts the full augmentation shape, `entry_collection` included.
- `src/librarian/tools/create.rs:55` declares the field, `:568` propagates it into the written row, and the test `create_augment_accepts_the_full_augmentation_shape` (`:2196`) pins it.
- Old behavior: the `augment` shortcut accepted only `prompt` and `params`. `entry_collection`, `render_template` and `params_schema` were silently ignored, leaving `entry_collection: null`. `find_matching_rules` / `find_global_rules` skip any tracker whose `entry_collection != "rules"`, so the artifact was invisible with no error. Hit twice 2026-07-06.
- The class is still open: `cluster/accepted-parameter-silently-dropped` (`IC-15`). Its remedy is a probe at each accepting site, not a fix at one.

## Closed

The augment shortcut no longer accepts entry_collection. src/librarian/tools/create.rs refuses augment.params and augment.entry_collection (params_write_refusal, E7b-2) and writes entry_collection None. The claim "accepts the full augmentation shape" is false. The class stays open as [[ic-15-accepted-parameter-silently-dropped:IC-15]].
