---
kind: entry
status: fixed
title: 'anchored-entries: the box block cuts no title, so three live entries with long titles exceed the 400-byte block limit'
closed: 2026-12-08
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-07 open -> done codescout:932ac8e9-8d09-4045-a04b-882f544e2e6a'
- '2026-12-08 done -> fixed codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
status_since: 2026-12-08
---

**What happens:** `emit_anchored_entries` (`src/engines/emitters.rs`) writes up to `ANCHORED_SHOWN` (3) lines `- {box_key} {key}: {title}` under the header `<!-- box entries anchored at {path}, once per agent; read one: codescout box <box> show <key> --full -->`. No part is cut. Entry keys are long slugs and titles are unbounded, so the block grows past 400 bytes. The S3 plan (`docs/superpowers/plans/2026-11-29-anchored-specs-s3-edit-time-push.md`, ruling R1) measured about 560 bytes with three long titles.

**Expected:** each agent-facing block is under 400 bytes (`docs/superpowers/specs/2026-11-29-anchored-specs-design.md` § Constraints). The same file already has `cut_to(s, max)`, which the S5 and S3 blocks use.

**Fix:** Done 2026-12-07. Added `entries_block_text` in `src/engines/emitters.rs` mirroring `documents_block_text`: cuts each title with `cut_to(title, DOCS_TITLE_MAX)`, picks the largest `n` in `1..=fresh.len().min(ANCHORED_SHOWN)` whose composed block (including the leading newline and `+N more` line) fits in `< DOCS_BLOCK_MAX` (400 bytes), stamps only those `n` entries in the ledger so the rest arrive on the next call, and when even the first entry overflows, keeps `{box_key} {key}` whole while cutting or dropping the title. Added tests `three_box_entries_with_long_titles_stay_under_the_block_limit_and_drain` and `a_box_entry_whose_key_exceeds_the_block_keeps_its_whole_key_and_drops_its_title`.

**Found:** 2026-11-29, review of the S3 plan at `c06dcaf4e`.

## Closed

Verified 2026-12-08: the fix commit is in HEAD and its regression tests pass (scripts/with-slot.sh cargo test --lib: 67 passed, 0 failed).
