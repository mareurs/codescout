---
kind: entry
status: fixed
title: A split add files child entries that are already over the entry cap, so their next growing edit is refused
anchors:
- src/memory/intent/boxes.rs sha256:a7466cc0ab74c3788dc288dcac69aaaaad30bf8f9edd6bc397f53c3b23353760
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-25 open -> fixed codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
severity: low
status_since: 2026-11-25
---

**Summary:** `file_split` refuses a section only when its text is longer than the cap, then appends `**Part of:** [[<index key>]]` to each child through `rewrite_entry(..., None, None, ...)`. The cap argument is `None`, so the result is never checked. A section near the cap becomes a child over it. The entry that `add` itself filed breaks the cap of its box.

**Symptom:** with `entry_cap: 200`, sections of 199 characters give children of 234 B; the `fence` probe gives children of 218 B and 193 B (the first is over). From then on any `edit` or `now` that grows such a child by one byte is refused with "move a section to a new entry".

**Reproduction:** `PROBE_DIR=/tmp/p bash docs/research/data/2026-11-25-phase-b-review/probe.sh c 'Fence notes' docs/research/data/2026-11-25-phase-b-review/b-fence.txt 200`; the printed body bytes of `first-part.md` are 218, above the cap of 200. Reproduced on 2026-11-25 at the tip of `experiments`.

**Root cause:** the section check in `file_split` and the append of the `**Part of:**` line (about 20 B plus the index key) are two steps, and the second has no cap check.

**Evidence:** the Opus review of phase B, finding I2 (`docs/research/data/2026-11-25-phase-b-review/2026-11-25-phase-b-review.md`); the probe above, repeated by the controller.

**Fix:** none yet. Reserve the room for the line in the section check (the index key is known from the title before the first write, see the entry on orphan children), or pass the cap to `rewrite_entry` and refuse before the first write.

**Tests added:** none.

## Fix provenance

- **SHA:** `08a0b406e3dc1368b11ffccf5cd5b62e924389c6` (`experiments`)
- **patch-id:** `9c3fb72ee6847bb726fb3de0a78a00ca6809a875`

## Closed

Fixed by `08a0b406e`: the section check adds the room of the `**Part of:**` line (20 B plus the date prefix and the slug of the index title) to the trimmed section text before it compares with the cap, so no child is over the cap after the split. Regression: `a_split_leaves_room_for_the_part_of_line` and the boundary test (200 B is filed, 201 B is refused). The success half of the boundary test is loose (`body.trim().len() <= 200`), so a drift of the fixed 20 B from the appended text would not be caught; deferred minor of the plan. Gate green 2026-11-25.
