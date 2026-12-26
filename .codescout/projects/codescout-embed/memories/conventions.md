# codescout-embed — Conventions

Checked against the code on 2026-12-26.

## Error Handling

- `anyhow` throughout; there is no `RecoverableError` in this crate. An error that a consumer classifies is an `EmbedError`.
- An error names the way out: the missing env var, the supported `local:` models, the replacement for `custom:`.
- Refuse a wrong shape (no data, too few vectors, only empty texts). Never return a placeholder vector: a 1-element
  sentinel once corrupted the store.

## Feature Gating

- `local.rs` is `#[cfg(any(feature = "local-embed", feature = "local-embed-dynamic"))]`; the two together are a
  `compile_error!`. `remote.rs` is `#[cfg(feature = "remote-embed")]`.
- `chunk_size_for_model`, `ceiling.rs`, `embedder.rs`, `bare_model_name` and `normalize_embeddings_base` are not gated:
  the root crate uses them in a build with no transport.

## The crate is published

- Removing a `pub fn` is a breaking change (`RemoteEmbedder::custom` stays for that reason alone).
- A rule that the root crate also needs lives here once and is imported there.

## HTTP clients

- `reqwest` has `rustls-no-provider`: call `install_default_crypto_provider()` before you build any client, for plain
  `http://` too, or `build()` panics.
- Build a client with `build_client`; only the short probes set their own timeout.

## Tests

- Read the environment once, in the constructor, and give it an injection seam (`custom_with`, `with_read_timeout`,
  `model_cache_dir`). `docs/conventions/test-env-isolation.md` has the rule.
- The 4 `ollama_*` tests are `#[ignore]`d and need a running Ollama. The other remote tests use in-process servers.
- `local.rs` tests run only with a local feature on; the ONNX weight tests fail when the weights are not on disk.
- `tests/ollama_probe_installs_its_own_crypto_provider.rs` is its own binary because the provider is process-global.

## Names

- `model_spec`: with its prefix (`local:AllMiniLML6V2Q`). `bare_model` / `model_id`: without it.
- `chunk_size`, `chunk_overlap`: characters. `max_tokens`: tokens.
