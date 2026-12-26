# codescout-embed — Architecture

Checked against the code on 2026-12-26. `symbols(path="crates/codescout-embed/src")` is the live index.

## Module Structure

```
src/
  lib.rs       — re-exports, create_embedder_with_config, chunk_size_for_model, bare_model_name,
                 normalize_embeddings_base (the last two are shared with the root crate)
  embedder.rs  — Embedder trait, Embedding, EmbedError and its two marker constants
  chunker.rs   — RawChunk, split, split_markdown, split_markdown_with_depth, chunk_markdown
  ceiling.rs   — EmbedCeiling, judge, budget_chars_for_tokens: does a chunk budget fit the server's context?
  local.rs     — LocalEmbedder (fastembed/ONNX; `local-embed` or `local-embed-dynamic`)
  remote.rs    — RemoteEmbedder, QueryPrefix, probe_ollama, probe_embed_ceiling (`remote-embed`)
```

## Embedder contract

- `dimensions()` of `RemoteEmbedder` is 0 until the first successful `embed()`. Embed a sample first when you need the value.
- `embed()` never adds a prefix; `embed_query()` applies the `QueryPrefix`. Swapping them puts stored vectors in query space.
- `EmbedError::{Connect, Status}` is the typed error contract. A consumer matches `CONNECT_FAILED_MARKER` and
  `STATUS_FAILED_MARKER`, never a literal of its own, and matches the marker before it looks at the server's body.

## `create_embedder_with_config(model, url, api_key)` — resolution order

1. `url` set: `RemoteEmbedder::from_url` with the bare model name. `url` with `local-dir:` is an error.
2. `local-dir:<path>`: `LocalEmbedder::from_dir`, no network. It assumes AllMiniLM-L6-v2-Q weights and cannot detect
   another model in that directory: the vectors are then silently wrong.
3. `local:<Variant>`: `LocalEmbedder::new`, which downloads on first use.
4. `ollama:<name>`: `probe_ollama` (2 s), then `RemoteEmbedder::ollama`; an unreachable daemon is an error, with no fallback.
5. `openai:<name>`: `RemoteEmbedder::openai`. `custom:` is removed and errors with a migration hint.
6. No prefix: tried as a local model name, else an error that lists the options.

## RemoteEmbedder

- `QueryPrefix` has three states: `Derive` (from the model name, the constructor default), `Explicit`, `Suppressed`. The root
  crate maps an unset `CODESCOUT_EMBEDDING_QUERY_PREFIX` to `Suppressed`, because the quantized CodeRankEmbed scores worse with a prefix.
- Batches of 32. `DEFAULT_MAX_ATTEMPTS` is 3 sends in all, the first included, with 500 ms and then 1 s between them;
  `with_max_attempts(1)` is fail-fast. A 4xx is never retried; a 5xx or a network error is.
- Two time bounds: 120 s between bytes (`CODESCOUT_HTTP_READ_TIMEOUT_SECS`) and 300 s for the whole request.
- A batch with only empty texts is an error. An empty text in a mixed batch gets a zero vector. A response with fewer
  vectors than inputs is an error. The body cap is 32 MiB.
- An API key over plain HTTP is refused, except to a loopback host (`is_https_or_loopback`). `RemoteEmbedder::custom` has no loopback exception.

## LocalEmbedder

- `Arc<Mutex<TextEmbedding>>`, all work on `spawn_blocking`. Dimensions come from a probe embedding.
- Texts go to ONNX in micro-batches sorted by length: 1 for dynamically quantized models, 8 for the others. One large
  batch pads every text to the longest and drove memory to 5–15 GiB.

## Chunking

- `split`: a line window with overlap; line numbers are 1-indexed.
- `split_markdown`: a new section at heading levels 1 to 3. Keep the 3: the code index's `chunk_id` holds `start_line`,
  so another depth invalidates every stored chunk. The librarian calls `split_markdown_with_depth(…, 6)`.
- `chunk_markdown`: by a token budget (4 chars per token), no line numbers.
- `chunk_size_for_model`: `max_tokens × 0.85 × 3` characters; an unknown model counts as 512 tokens (1305 chars). A `local:`
  model is clamped to 512 tokens, because fastembed truncates there whatever the model advertises.
