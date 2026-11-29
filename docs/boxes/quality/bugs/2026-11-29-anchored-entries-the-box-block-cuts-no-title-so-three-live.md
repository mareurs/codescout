---
kind: entry
status: open
title: 'anchored-entries: the box block cuts no title, so three live entries with long titles exceed the 400-byte block limit'
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
status_since: 2026-11-29
---

**What happens:** `emit_anchored_entries` (`src/engines/emitters.rs`) writes up to `ANCHORED_SHOWN` (3) lines `- {box_key} {key}: {title}` under the header `<!-- box entries anchored at {path}, once per agent; read one: codescout box <box> show <key> --full -->`. No part is cut. Entry keys are long slugs and titles are unbounded, so the block grows past 400 bytes. The S3 plan (`docs/superpowers/plans/2026-11-29-anchored-specs-s3-edit-time-push.md`, ruling R1) measured about 560 bytes with three long titles.

**Expected:** each agent-facing block is under 400 bytes (`docs/superpowers/specs/2026-11-29-anchored-specs-design.md` § Constraints). The same file already has `cut_to(s, max)`, which the S5 and S3 blocks use.

**Fix idea:** cut each title with `cut_to`, and stop adding lines when the next one would pass the limit, as S3 Task 2 does for documents. Keep the "+k more arrive on the next call" line inside the limit.

**Found:** 2026-11-29, review of the S3 plan at `c06dcaf4e`.
