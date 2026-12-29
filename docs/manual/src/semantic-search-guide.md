# Semantic Search Guide

Semantic search lets you find code by describing what it does rather than
knowing what it is called. This page walks you through the full setup from
choosing a backend to writing effective queries. For a reference of the
individual tools, see [Semantic Search Tools](tools/semantic-search.md).

> For an explanation of how semantic search works under the hood — chunking,
> scoring, and when to use it vs symbol tools — see
> [Semantic Search Concepts](concepts/semantic-search.md).

## Choosing an Embedding Backend

codescout selects a backend from the `[embeddings]` block in
`.codescout/project.toml` — or from `~/.config/codescout/config.toml`, which supplies
the same fields as a machine-wide default.

**Setting `url` selects an endpoint directly**, and `model` is then the name sent in
the request body:

```toml
[embeddings]
model = "mxbai-embed-large"
url = "http://localhost:1234/v1"
```

With no `url`, the model string's prefix selects the backend:

| Prefix | Example | When to use |
|--------|---------|-------------|
| `local:` | `local:AllMiniLML6V2Q` | Offline / air-gapped, no daemon, no server |
| `local-dir:` | `local-dir:/path/to/weights` | Offline host with no network at all |
| `ollama:` | `ollama:mxbai-embed-large` | A running Ollama daemon |
| `openai:` | `openai:text-embedding-3-small` | OpenAI directly, cloud cost |

The `custom:<model>@<url>` prefix this table listed until 2026-09-17 was **removed**
and now hard-errors. Use the `url` + `model` pair above.

**Recommended starting point:** the bundled `local:AllMiniLML6V2Q` — no setup
required, works offline, downloads ~22 MB on first use, and is what you get with no
`[embeddings]` block at all. For higher search quality or multi-project setups, see
[Embedding Backends](configuration/embedding-backends.md).

## Setting Up Ollama

Install Ollama, pull the default model, and verify it responds correctly before
touching `project.toml`.

```bash
# Install Ollama (Linux/macOS)
curl -fsSL https://ollama.com/install.sh | sh

# Pull the default model
ollama pull mxbai-embed-large

# Verify the embedding endpoint is responding
curl http://localhost:11434/v1/embeddings \
  -H "Content-Type: application/json" \
  -d '{"model": "mxbai-embed-large", "input": "test"}'
```

A successful response looks like:

```json
{
  "object": "list",
  "data": [{ "object": "embedding", "index": 0, "embedding": [0.012, -0.034, ...] }],
  "model": "mxbai-embed-large"
}
```

If `curl` returns a connection error, Ollama is not running. Start it with
`ollama serve` in a separate terminal and retry.

If you run Ollama on a non-default host or port, set the `OLLAMA_HOST`
environment variable before starting Claude Code:

```bash
export OLLAMA_HOST=http://192.168.1.10:11434
```

## Configuring codescout

The `[embeddings]` section of `.codescout/project.toml` controls which
model is used and how files are chunked. The defaults work well for most
projects:

```toml
[embeddings]
model = "local:AllMiniLML6V2Q"
```

`model` is the only setting you need to change. Chunk size is derived
automatically from the model's context window — no manual tuning required.

To use OpenAI instead, set the model and export your API key:

```toml
[embeddings]
model = "openai:text-embedding-3-small"
```

```bash
export OPENAI_API_KEY=sk-...
```

## Building the Index

Once `project.toml` is configured (or using the default), build the index:

```sh
codescout index
```

Run it through `run_command`. What happens internally:

1. codescout walks the project tree, skipping directories listed in
   `ignored_paths` (by default: `.git`, `node_modules`, `target`,
   `__pycache__`, `.venv`, `dist`, `build`, `.codescout`).
2. Each source file is split into chunks using an AST-aware chunker. Each
   top-level function, method, or class becomes its own chunk. Oversized
   containers (impl blocks, classes) are recursively split into one chunk per
   inner method plus a header chunk for the container signature. Chunk size is
   derived from the model's context window — no configuration needed.
3. Each chunk is sent to the configured embedding backend, which returns a
   dense vector.
4. The vectors and chunk metadata are stored in
   `.codescout/embeddings.db` (SQLite).

**How long it takes:** With Ollama on a modern laptop, expect roughly 80–120
files per minute. OpenAI's API is faster in wall-clock time because requests
are batched and network latency is low — typically 3–5x faster for large
projects. A 10,000-line project usually indexes in under two minutes with
either backend.

**Incremental updates:** Running `codescout index` again after editing a few
files is cheap. codescout hashes each file's content and only re-embeds
files whose hash has changed since the last run. Unchanged files are skipped
at negligible cost.

**Force reindex:** Use `codescout index --force` when you change the `model` in
`project.toml`. Vectors from different models are not comparable, so the entire
index must be rebuilt:

```sh
codescout index --force
```

You can check index health at any time:

```json
{ "name": "workspace", "arguments": { "action": "status" } }
```

The output shows `config.embeddings.model` (from `project.toml`) and
the `index.model` (what was used to build the current index). If they
differ, a force reindex is needed.

## Searching Effectively

### Natural Language Queries

Describe what the code does in plain language. You do not need to know the
function name or file location:

```json
{ "name": "search_by_description", "arguments": { "query": "how errors are handled" } }
```

```json
{ "name": "search_by_description", "arguments": { "query": "database connection setup" } }
```

```json
{ "name": "search_by_description", "arguments": { "query": "authentication token validation" } }
```

Concrete, specific queries outperform vague ones. Prefer "retry logic with
exponential backoff" over "error handling". Prefer "connection pool
initialization" over "database".

### Code Snippet Queries

Paste a function signature or a short snippet as the query to find similar
code elsewhere in the project. This is useful for spotting duplication or
locating the canonical version of a pattern:

```json
{
  "name": "search_by_description",
  "arguments": {
    "query": "fn connect(host: &str, port: u16) -> Result<Connection>"
  }
}
```

### Interpreting Scores

A result has a `score` when the stack has one to give. The hybrid stack ranks by
rank fusion and gives none unless a reranker runs; `score_note` then says so. A
dense-only stack gives a similarity between 0 and 1:

| Score range | Interpretation |
|-------------|----------------|
| > 0.85 | Strong match — the chunk directly addresses your query |
| 0.6 – 0.85 | Related — the concept is present but may not be the primary focus |
| < 0.6 | Tangential — treat as background context at best |

The top result is not always the most useful one. Code comes first and documents
follow, each group in its own order, so scan the top of both groups before
drilling into any single chunk.

### Recommended Workflow

Semantic search is the entry point for concept-first exploration. After finding
relevant chunks, use the symbol tools to navigate the surrounding code:

1. `search_by_description` — find the files and line ranges where a concept lives.
2. `symbols` on those files — see the surrounding structure.
3. `symbols` with `include_body: true` — read the exact implementation.
4. `references` — trace callers if needed.

## Tuning

### Chunk Size

Chunk size is **not configurable** — it is derived automatically from the
model's published context window using the formula:

```
chunk_size = max_tokens × 0.85 × 3 chars/token
```

The 0.85 factor leaves headroom for tokenisation variance; 3 chars/token is a
conservative lower bound for mixed code and prose. Representative values:

| Model | Context | Chunk budget |
|---|---|---|
| `ollama:mxbai-embed-large` | 512 tokens | ~1 300 chars |
| `ollama:nomic-embed-text` | 8 192 tokens | ~20 900 chars |
| `openai:text-embedding-3-small` | 8 191 tokens | ~20 900 chars |
| `local:JinaEmbeddingsV2BaseCode` | 8 192 tokens | ~20 900 chars |
| `local:AllMiniLML6V2Q` | 512 tokens | ~1 300 chars |
| `local:AllMiniLML6V2Q` | 256 tokens | ~650 chars |

Because AST chunking splits at function/method boundaries rather than at
character counts, most chunks are well within the budget regardless of model.
The budget mainly controls when a single oversized node is recursively split
into inner methods.

### Model Choice

The embedding model has the largest effect on search quality. General-purpose
text models (`nomic-embed-text`, `text-embedding-3-small`) work well for
documentation and comments. Code-specific models
(`local:JinaEmbeddingsV2BaseCode`) tend to perform
better on function signatures and code identifiers.

After changing the model, always run `codescout index --force`.

## Troubleshooting

**"No results" or empty results list**

The index may not be built yet. Run `workspace(action: status)` to check. If
`index.indexed` is false, run `codescout index`. If the index exists but results are
empty, the query may be too generic — try a more specific description.

**"Connection refused" when indexing**

An external embedding server (Ollama, llama.cpp, etc.) is not running. Start
it, or switch to the bundled model by setting `model = "local:AllMiniLML6V2Q"`
in `.codescout/project.toml`.

**"Model not found" error**

The model has not been pulled. For Ollama, run `ollama pull <model-name>` (or
whatever model is configured) and retry.

**Stale results after editing many files**

Run `codescout index` without extra arguments. The incremental update will re-embed
only the files that changed.

**Results seem wrong after changing the model**

The index was built with a different model and the vectors are no longer
compatible. Run `codescout index --force`. You can confirm the
mismatch by checking `workspace(action: status)`: if the config model and the index model
differ, a force reindex is required.

**Indexing is very slow**

If using an external server (Ollama, llama.cpp), check it is running locally
and not routing over a slow network connection. The bundled `local:AllMiniLML6V2Q`
model runs in-process and avoids network overhead. For the fastest throughput on
large projects, `openai:text-embedding-3-small` batches requests via API.
