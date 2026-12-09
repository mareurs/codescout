---
kind: entry
status: fixed
title: A fix for one Critical introduced another
closed: 2026-08-11
created: 2026-08-11
entry_kind: finding
status_since: 2026-08-11
archived: 2026-11-28
---

## F-4 — A fix for one Critical introduced another

**Observed:** Task 8, round 2.

**Got:** the round-1 fix for the inert guard ([[knowledge-log-local-onnx-embedding-session-log:F-2]]) introduced `known_dim()`, which returned `Some(0)` for a remote-resolved backend — `RemoteEmbedder::dimensions()` is 0 until the first embed. `Some(0).or(pin)` short-circuits, so an operator pin could not rescue it, and the guard then errored on every query, self-sustainingly: it runs before the embed that would populate the dimension. A permanent wedge.

**Probable cause:** two nearly-identical predicates one line apart. `build_embedder` selects the adapter on `embedder_url.is_none()`; `backend_is_local` additionally requires a `local:` prefix. The new code's comment assumed the second.

**Fix:** translate the sentinel at the boundary (`Some(d).filter(|d| *d > 0)`).

**Severity:** high. Notably it landed in the exact branch whose mutation had *survived* in the same review — an uncovered branch is where the next bug lands.

**Status:** fixed-verified. The same sentinel gap was later found in the sibling `new()` by the final whole-branch review and fixed there too.

**Index row:** | F-4 | 2026-08-11 | high | regression | fixed-verified | A fix for one Critical introduced another, in the branch it had just proven untested |
