---
kind: entry
status: mitigated
title: Spec D3 said core verbs write anchors through a lifecycle write function; box core part 2 lets box functions reach a file only through DocDoor JSON, which refuses reserved names
closed: 2026-11-22
created: 2026-11-22
entry_kind: finding
status_since: 2026-11-22
archived: 2026-11-28
---

## F-2 — Spec D3 said core verbs write anchors through a lifecycle write function; box core part 2 lets box functions reach a file only through DocDoor JSON, which refuses reserved names

**Observed:** 2026-11-22, the reconnaissance before writing `docs/superpowers/plans/2026-11-22-box-timeline.md`.

**Plan said:** spec D3, writer's call 1: "Only the core verbs … write it, through a lifecycle write function that takes anchor targets, not hashes".

**Reality:** on `feat/box-core-part-2-20261121`, every box function (`file_entry`, `box_close_with`, `box_now`, in `src/memory/intent/boxes.rs`) reaches a file only through `DocDoor::call(input: Value)`, a JSON `doc` call; the two implementations are `LibrarianDoor` (`src/cli/boxes/door.rs`) and the MCP memory route's `AdapterDoor`. The door refuses every reserved name as a field (`render_entry`, `write.rs:661`; `apply_fields`, `write.rs:419`), and the `patch` keys of `doc(update)` are a closed list in the advertised schema, so a new key costs tool-surface characters.

**Resolution:** `DocDoor::set_anchors(id, &[Anchor])` with a default refusal; `LibrarianDoor` implements it through an in-crate writer (`src/librarian/tools/lifecycle_anchors.rs`, plan Task 6) that reuses `ReadDoor::text_for_write` and `write_catalogued_file` as `update::call` does. No public parameter; the memory route refuses. Spec D3 and writer's call 9 updated.

**Cost if not caught:** a Task 6 implementer would have either bypassed the door with a direct file write (no catalog refresh, no link refusal) or added an undocumented `patch` key (doc-vs-code drift against the closed key list).

**Severity:** med

**Status:** mitigated

**Valid:** dated 2026-11-22

**Index row:** | F-2 | 2026-11-22 | med | architectural | mitigated | **Spec D3's anchor write path did not exist in part 2's shape** — revised to `DocDoor::set_anchors` |
