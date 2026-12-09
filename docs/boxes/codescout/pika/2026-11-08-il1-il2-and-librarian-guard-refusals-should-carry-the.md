---
kind: entry
status: proposed
title: IL1, IL2 and librarian-guard refusals should carry the tripped predicate and a pre-filled replacement call
created: 2026-11-08
entry_kind: hookify
status_since: 2026-11-08
---

### H-16 — IL1, IL2 and librarian-guard refusals should carry the tripped predicate and a pre-filled replacement call

**Valid:** dated 2026-11-08

**Evidence:** [[codescout-pika:U-55]] (`il1_read_overlaps_symbol`: 181 in 2026-10-25..2026-11-08, 316 lifetime), [[codescout-pika:U-56]] (`il2_structural_edit`: 131, 236 lifetime), [[codescout-pika:U-57]] (`librarian_managed_artifact`: 97, 178 lifetime). `pika_observations` ids 9, 10, 13. All three are already refused by the substrate.

**Predicate (hint at refusal):** the refusal text for each family states the predicate that tripped it: IL1 "range L-M overlaps symbol `name` (L1-L2)", IL2 "new text defines `fn`/`def`", librarian "path is a managed tracker (id ...)", each with the exact replacement call pre-filled (for the librarian case the `doc(action=get, id=...)` call with the real id).

**Decision:** warn-level text change on an existing deny; no new gate and no deny to remove. Do not deny `read_file` on source by extension (see [[codescout-pika:H-7]], rejected).

**Measurement caveat:** the raw IL1 predicate "read of a source file" is a 98% false positive (1845 of 1875 source reads in the window are ranged and allowed). Never build a hook on it.

**Promote-when:** a Pika audit shows the family's per-session repeat rate falls after the text lands. Rejected if the counts do not move over two windows.

**Status:** warn (proposal, not shipped).
