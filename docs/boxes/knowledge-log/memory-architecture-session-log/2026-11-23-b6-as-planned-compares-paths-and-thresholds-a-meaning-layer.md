---
kind: entry
status: done
title: 'B6 as planned compares paths and thresholds a meaning layer that is blind to today''s entries: built as a target check plus a words hint'
closed: 2026-11-23
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
archived: 2026-11-30
---

## F-11 — B6 as planned compares paths and thresholds a meaning layer that is blind to today's entries: built as a target check plus a words hint

**Valid:** dated 2026-11-23

**Observed:** B6 of the S1 plan on `experiments` at 46fb958d3. Four differences from the plan:

1. **Anchors compare as targets, not as paths.** The plan checks "a path shared with `entry.anchors`". A test of the door (`src/cli/boxes/door.rs`, `the_door_writes_anchors_by_key_on_an_opted_in_checkout`) files two decisions anchored at `src/a.rs#f` and `src/a.rs`; a path rule would refuse the second. Real decisions anchor different symbols of one file. The check is `anchors_overlap`: the same file and the same fragment, or one of the two on the whole file. Two symbols of one file do not clash.
2. **No meaning layer.** The plan refuses on a semantic distance (`DUPLICATE_MAX_DISTANCE`, `RELATED_MAX_DISTANCE`) taken from task A3. A3 is open: it needs about 40 title pairs that the operator labels, and [[knowledge-log-memory-architecture-session-log:F-6]] shows that the index lacks entries filed since its last refresh, so a same-day duplicate is exactly what the layer cannot see. B6 builds the anchor layer as a refusal and a words layer as a hint: every add answers `related` (at most 3) for live entries that share at least two words with the title and at least half of the words of the shorter title. It refuses nothing, so no threshold is guessed. The rule is not calibrated; `related_by_words` says so. When A3 has its labels, the refusal threshold can replace or join the words rule.
3. **No new fields on `NewBoxEntry`.** The plan adds `distinct_from` and `anchors` to it, and sixteen literals name them. B6 adds `AddContext {anchors, distinct_from}` and `file_entry_in`; `file_entry` delegates to it with a default context. `file_decision` takes `distinct_from` as an argument and passes its anchors on. The CLI reads a top-level `distinct_from` array of the JSON (an unknown key is still refused, and the list of accepted keys now names it).
4. **The memory route gets no `distinct_from`.** The plan moves `fields.distinct_from` on `memory(box, add)`. That route cannot write anchors, and the words layer refuses nothing, so the key would have no effect. It returns when a layer there can refuse.

**Result:** An add whose anchor a live entry holds is refused with `NearDuplicate` (the key, the title and the anchor; hint: edit that entry, or send `{"distinct_from": ["<key>"]}`). Listed `related` entries are an anchor match declared distinct, then word matches. The CLI prints `related: <key> [anchor|words]; …` after the key, and `--json` carries `related`. Tests: 7 in `src/memory/intent/boxes.rs`, 1 over the real door in `decisions.rs`, 3 in `src/cli/boxes/write.rs`.

**Not found by tests, found by clippy:** three lints in my own code (`contains`, `sort_by_key`, `from_ref`), fixed before the commit.

**Index row:** | F-11 | 2026-11-23 | med | plan-drift | fixed-verified | **B6 as planned compares paths and thresholds a meaning layer that is blind to today's entries: built as a target check plus a words hint** |
