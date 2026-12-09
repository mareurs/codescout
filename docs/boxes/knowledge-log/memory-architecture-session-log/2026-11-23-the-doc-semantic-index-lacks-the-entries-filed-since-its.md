---
kind: entry
status: open
title: The doc semantic index lacks the entries filed since its last refresh, so a duplicate check by meaning cannot see the likeliest duplicates
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
---

## F-6 — The doc semantic index lacks the entries filed since its last refresh, so a duplicate check by meaning cannot see the likeliest duplicates

**Observed (2026-11-23, main checkout `experiments`, old catalog):** `doc(find, semantic=…)` ranks a box entry dated 2026-11-22 by its own title and does not rank one dated 2026-11-23. The nearest hits for the exact title of the proposal filed that morning (`docs/boxes/knowledge/adr/2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a.md`) are unrelated documents at distance about 0.44.

**Plan said:** layer 3 of the duplicate check (S1.5, plan Task B6) asks `live_entries(door, &bx, Some((title, 3)))` and refuses an entry whose `distance` is at or below a calibrated threshold (`DUPLICATE_MAX_DISTANCE`, plan Task A3).

**Reality:** the search only ranks what the index embedded at its last refresh. A duplicate of an entry filed in the same session, or on the same day by a peer session, is the likeliest duplicate, and it is the one the search cannot see.

**Probes (run from the repository root; single-quoted JSON, as the door requires):**
- `codescout box adr find --meaning "a dead artifact id citation is refused at commit time" --json` returns `hits: []` and the scope line "none of the 25 entries of the folder ranked, and an entry the index has not embedded is never ranked". All 25 entries of the `adr` box were filed on 2026-11-22 or 2026-11-23.
- `codescout call doc '{"action":"find","semantic":"memory","filter":{"rel_path":{"contains":"docs/trackers/ledgers/"}},"limit":3}'` ranks three bug entries dated 2026-11-21 and 2026-11-22. The same call with `gate` and `worktree` ranks entries dated 2026-11-22.
- Own-title test in `docs/boxes/quality/bugs/`: the bug "memory action delete answers ok for a topic only the project holds" (2026-11-22) is in its own page of 5; the bug "a lock kept by a child of a dead owner is named as such" (2026-11-23; 9 bugs of that date exist) is not.
- The same title query with no folder filter ranks documents under `docs/issues/` and `docs/superpowers/` and no entry of the day.

**Not established:** why the index is behind (no reindex since 2026-11-22, or `doc(create)` does not embed the new entry; E6 plan R11 says the old indexer runs only on an explicit `reindex`), and whether a reindex fixes it. I did not run a reindex: it writes the catalog and the vector store that other sessions use. The check covers the old catalog on `experiments`; E6a's derived index is another code path (`find.rs` +422 lines on that branch) and was not tested.

**Consequence for the design:** a duplicate check that depends on the index fails open for fresh entries, in the very case that matters. The check should read what `open_box` already reads: every live entry's title and body from the folder, in the same process, with no embedder and no index.

**Proposed change (not applied; the operator decides):** replace layer 3 "by meaning" with "by words": the normalised title tokens of the new entry against those of each live entry, as a token overlap (Jaccard) over the title, with a threshold fixed on the pairs of the 340 live entries by reading the folders offline (plan Task A3, with no index). Keep the anchor layer. The semantic layer can come back as an addition when the index is shown to be fresh. This follows the repository's Iron Law for agents: one model, one method per job, no extra call, no dependency on a running embedder.

**Valid:** dated 2026-11-23

**Index row:** | F-6 | 2026-11-23 | high | plan-drift | open | **The semantic index lacks entries filed since its last refresh; the meaning layer of the duplicate check is blind to same-day duplicates** |
