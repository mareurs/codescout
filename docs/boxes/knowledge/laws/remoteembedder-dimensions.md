---
kind: entry
status: in-force
title: RemoteEmbedder Dimensions
anchors:
- crates/codescout-embed/src/remote.rs#RemoteEmbedder/dimensions sha256:1f227abf7c2fb08cc9d1ca0523c745f84ee2bd9ad284020387339d0cbeb16238
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
revisit_by: 2027-02-21
status_since: 2026-11-26
---

`RemoteEmbedder.dimensions()` (`crates/codescout-embed/src/remote.rs`) returns `0` until after the first successful `embed()` call (cached lazily in an `Arc<AtomicUsize>`). Callers needing a non-zero dimension must embed a sample text first.
