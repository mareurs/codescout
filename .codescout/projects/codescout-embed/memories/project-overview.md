# codescout-embed — Project Overview

Checked against the code on 2026-12-26.

## Purpose

The embedding primitives of codescout: text chunking, the `Embedder` trait, a remote backend (OpenAI-compatible HTTP,
Ollama), a local backend (fastembed/ONNX) and the chunk size of a model. Its one consumer in this repository is the root
crate `codescout`, whose librarian is a module (`src/librarian/`), no crate of its own. The crate owns the remote dense
transport ([[2026-11-23-codescout-embed-owns-the-remote-dense-embedding-transport]]).

## Package

- Crate `codescout-embed` v0.2.1, at `crates/codescout-embed/`.

## Features (none is on by default)

- `remote-embed`: HTTP embeddings (`reqwest` 0.13, `rustls` with ring). The root crate has it in its default set.
- `local-embed`: ONNX through `fastembed` 5, with a static ONNX Runtime.
- `local-embed-dynamic`: the same with `onnxruntime` loaded at run time (windows-gnu). Not together with `local-embed`.

Local weights (22 to 547 MB) download on first use to `<user cache dir>/codescout/fastembed`. `FASTEMBED_CACHE_DIR`
overrides it, and `HF_HOME`, when set, replaces both.

## Local models

`local:AllMiniLML6V2Q` (384 dims, about 22 MB) is the recommended one. The full list is in the error of `parse_model`
(`src/local.rs`). `BGESmallENV15Q` is deprecated: it is GPU-only and crashes on CPU.

## Model spec

`local:<Variant>`, `local-dir:<path>`, `ollama:<name>` (`$OLLAMA_HOST`), `openai:<name>` (`api_key` or `OPENAI_API_KEY`),
or any name with an explicit `url`. The resolution order is in the `architecture` memory.
