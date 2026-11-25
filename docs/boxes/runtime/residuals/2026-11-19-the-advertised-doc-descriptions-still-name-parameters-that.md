---
kind: entry
status: done
title: The advertised doc descriptions still name parameters that left the advertised schema
closed: 2026-11-20
created: 2026-11-19
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-20 open -> done codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: docs/superpowers/plans/2026-11-19-nine-doc-actions-leave-the-mcp-list.md
status_since: 2026-11-20
---

Step 2 removes nine actions and 17 parameters from the advertised schema, but it rewrites only the labels (`<a>/<b>:` before the first colon) of kept parameters. The prose of kept descriptions still names hidden things: the `augment` object says "see the top-level `merge` property" (`merge` is hidden); `force` and `limit` and `fields` describe behaviour of hidden actions in their text; the `augment` object's label is only `augment`, so the label rule leaves it unchanged (plan ruling R1, pinned by a test).

**Closed 2026-11-20.** Landed on `experiments` as `5cd170d18`, `f9322d61a` and `ca2557bb3` (patch-id `76ee08cebf0cb8625a5a072e7e0030fbef2b85ae` over `d274c6ea4..ca2557bb3`). Seven description edits (`DOC_TEXT_EDITS`) and one nested removal (`DOC_HIDDEN_NESTED`, `augment.params_path`) in `src/librarian/advertised.rs`. Two tests now walk every advertised property description for hidden parameter names. Hidden action names stay in prose on purpose.

**What closed it:** reword those descriptions in `src/librarian/tools/artifact.rs` so that an advertised description names only advertised things, then tighten the label test in `src/librarian/advertised.rs` (it skips the pinned gap set today). It may free a little more of the 2566 characters of headroom.

**Instrument limit:** the list was found by reading the schema text in the final review, not by a mechanical scan.
