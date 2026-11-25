---
kind: entry
status: accepted
title: codescout-embed owns the remote dense embedding transport; the root keeps the vocabulary and the sparse leg
anchors:
- crates/codescout-embed/src/remote.rs#QueryPrefix sha256:4ce7429080bb8ec9b797efd19f2c50c8347c078561cbfb231b1d7698856b90c0
- src/retrieval/embedder.rs#EmbedderHttp/remote_dense sha256:f720aeabb2a36fd36fac68c2675a3158de5edc61749f1ac57f4d34bf1eb1ba28
- crates/codescout-embed/src/embedder.rs sha256:f07ad322be07e68031fd705e3e9cfa1b0faab8fb6b81e1979dc80dc522aaac36
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-23 accepted confirmed codescout:85b4e250-2773-4d70-a678-6ed309250f04'
source: migrated from docs/adrs/2026-07-25-embedding-transport-boundary.md on 2026-11-23
status_since: 2026-11-23
---

**Decision:** `codescout-embed` is the one owner of the remote dense embedding transport (`RemoteEmbedder`), and it publishes the contracts its callers depend on: a three-state query prefix (`QueryPrefix::Derive`, `Explicit`, `Suppressed`) and a typed connect error (`EmbedError::Connect`); the root crate keeps the embedding vocabulary and the sparse leg in `EmbedderHttp`, which delegates its dense leg to `RemoteEmbedder`.

**Scope:** The remote dense embedding path of codescout's retrieval and memory, and the plaintext-key guard `is_https_or_loopback`, which exists once, in the crate. Not covered: the sparse (SPLADE/TEI) leg and the reranker, which stay in the root crate; the local ONNX backends; the root manifest, which keeps `reqwest` and `rustls` (see What no longer holds).

**Context:** Decided 2026-07-25 as a proposal, from a dependency-leanness review. Two live embedding stacks existed, split by consumer rather than by capability: `RemoteEmbedder` in the crate served the librarian, and the root's own `EmbedderHttp` served retrieval and memory, with the plaintext-key guard, the rustls provider installer and the OpenAI wire structs duplicated, and a manifest comment saying the HTTP client was already the crate's. On the dense path the crate was better (URL normalization, empty-input handling, response cap); the sparse leg (a batch cap of 8, positional re-expansion around empty strings, backoff on 424/429/5xx) is operational knowledge of one deployment and was kept out of the crate. Three contracts had to be reconciled before a swap: the connect-error marker that `semantic_search` routes on, the dimension check (which stays in the caller), and the query prefix, where the crate derived a prefix from the model name while the benchmarked default (CodeRankEmbed Q4_K_M) scores 37 with no prefix and 34 with it.

**What no longer holds:** The 2026-07-25 text also decided that `EmbedderHttp` is replaced by `RemoteEmbedder` and that the root crate drops `reqwest`, `rustls` and `install_default_crypto_provider` entirely (Stage 3). That half was declined on 2026-09-06 (T9 and T16 of the closed tracker `docs/trackers/archive/resume-embedding-transport-stages-1-3.md`): on the tracker's own measurement it bought manifest honesty and zero crates. As of 2026-11-23, `EmbedderHttp` still exists with its own `reqwest::Client` for the sparse leg; `reqwest` and `rustls` stay in the root manifest as optional dependencies of the `remote-embed` feature, which is in `default` and which `server-stack` enables; and `install_default_crypto_provider` is still in `src/lib.rs`. The plan to gate the sparse client on `server-stack` was built as a gate on `remote-embed`.

**Alternatives considered:**
- Split `embedder.rs` in place and gate the HTTP half, and stop there. Lost as the end state: it makes the duplicate a permanent resident of the root crate. It was kept as the first stage.
- Move the sparse leg into the crate too and retire `EmbedderHttp`. Lost: the crate would carry SPLADE/TEI policy for one consumer that the librarian never uses.
- Leave it. Lost: a plaintext-key policy kept in sync by a doc comment is one edit from silent divergence.
- A new root-side trait over both embedders. Lost: the crate already has the `Embedder` abstraction with two implementations.

**Consequences:** Now easier: one place to add a remote provider or change the plaintext-key policy; the root's dense leg has the crate's URL normalization, empty-input handling and response cap; the connect error is a type, not a substring. Now harder: the connect contract crosses a crate boundary (the crate must not learn about `semantic_search`); the root maps its configuration onto the crate's prefix states, and an unset `CODESCOUT_QUERY_PREFIX` must map to `Suppressed`, never to `Derive`, or the default deployment silently loses about 3 benchmark points; the root's dense leg is kept fail-fast (`with_max_attempts(1)`), unlike the crate default.

**Change scenarios absorbed:** Add or change a remote dense provider: one implementation. Change the plaintext-key policy: one guard. Not absorbed: two sparse backends, or a librarian that needs sparse.

**Revisit-when:** Sparse embedding leaves the retrieval stack: then `EmbedderHttp` has no remaining reason and can be deleted, with `reqwest` and `rustls` if nothing else needs them. A third consumer needs dense embedding: then the crate must own the dimension contract too. The root's dense batch size is raised: that is a measured change against a real embedding server, not a refactor detail.

**Evidence:** As of 2026-11-23:
- `crates/codescout-embed/src/remote.rs:100-160`: `QueryPrefix` with `Derive` (default), `Explicit(String)`, `Suppressed`, and `resolve`, its doc citing the 37-against-34 benchmark; `:69`, `is_https_or_loopback`; `:533`, `embed` returns `EmbedError::Connect`.
- `crates/codescout-embed/src/embedder.rs:42`: `pub enum EmbedError`.
- `src/retrieval/embedder.rs:150-199`: `EmbedderHttp`, gated on `remote-embed`, holding `client: reqwest::Client`, `dense_only`, `sparse_batch_cap` and `dense: OnceCell<RemoteEmbedder>`; `:479-511` (`remote_dense`): an empty prefix maps to `Suppressed`, a set one to `Explicit`, built with `with_max_attempts(1)`; `:318`, the root calls the crate's `is_https_or_loopback`.
- `src/tools/semantic/semantic_search.rs:1515`: a test that renders the crate's `EmbedError::Connect` through the classifier.
- `Cargo.toml:90,93`: `reqwest` and `rustls`, both `optional = true`; `:209`, `default = ["remote-embed", "http"]`; `:217`, `remote-embed` enables `dep:reqwest` and `dep:rustls`; `:227`, `server-stack` includes `remote-embed`.
- `src/lib.rs:21`: `install_default_crypto_provider`.
