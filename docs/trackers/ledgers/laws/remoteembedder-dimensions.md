---
kind: entry
status: in-force
title: RemoteEmbedder Dimensions
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

`RemoteEmbedder.dimensions()` (`crates/codescout-embed/src/remote.rs`) returns `0` until after the first successful `embed()` call (cached lazily in an `Arc<AtomicUsize>`). Callers needing a non-zero dimension must embed a sample text first.
