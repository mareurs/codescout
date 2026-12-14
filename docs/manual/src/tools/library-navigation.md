# Library Navigation

These two tools let you register, inspect, and semantically search third-party
library source code — directly from within your agent workflow, without leaving
the project.

All library access is **read-only**. Editing tools operate only on project code.

> **Not in `tools/list`.** The `scope` parameter and the `libraries` and `register_library` actions of
> `workspace` are not advertised to agents. They still work for a caller that passes them, and
> auto-discovery registers libraries without any call.

> **See also:** [Library Navigation](../concepts/library-navigation.md) — how
> auto-discovery works, the scope parameter, and when to navigate library source.

---

## Auto-discovery

The most common way libraries enter the registry is automatically: when an LSP
`symbol_at` request returns a path outside the project root (e.g. a Rust
crate in `~/.cargo/registry/`, a Python package in `.venv/`), codescout
walks the parent directories looking for a package manifest (`Cargo.toml`,
`package.json`, `pyproject.toml`, `go.mod`) and registers the library.

After auto-discovery, symbol navigation tools can follow references into library
code without any manual setup. Pass `scope` to target libraries in a search (see below).

---

## `scope` parameter

Once libraries are registered, an optional `scope` string is read by the symbol and search tools:

| Value | What it searches |
|---|---|
| `"project"` (default) | Only project source code |
| `"lib:<name>"` | A specific registered library, e.g. `"lib:serde"` |
| `"libraries"` | All registered libraries |
| `"all"` | Project source + all libraries |

Tools that accept `scope`:
`symbols`, `references`, `search_by_description`

All results include a `"source"` field (`"project"` or `"lib:<name>"`) to
distinguish origin.

---

## `workspace(action: libraries)` and `workspace(action: register_library)`

The library registry is part of `workspace`. Two `Tool` bodies serve the actions; the `Tool Docs Sync`
CI gate diffs their names against the headings of this directory.

## `list_libraries`

The body of `workspace(action: libraries)`.

## `register_library`

The body of `workspace(action: register_library)`. With `[libraries] auto_index = true` the
registration starts the library's index in the background.

**Purpose:** `libraries` shows all registered libraries, their root paths, and whether a
semantic index has been built for each. `register_library` registers a library manually.

**Parameters:**

| Name | Type | Required | Default | Description |
|------|------|----------|---------|-------------|
| `action` | string | yes | — | `"libraries"` or `"register_library"` |
| `path` | string | for `register_library` | — | Root path of the library to register |
| `name` | string | no | — | Friendly name for the library (inferred from manifest if omitted) |
| `language` | string | no | — | Primary language (inferred from manifest if omitted) |

**Example (libraries):**

```json
{ "action": "libraries" }
```

**Output:**

```json
{
  "libraries": [
    {
      "name": "serde",
      "root": "/home/user/.cargo/registry/src/index.crates.io-6f17d22bba15001f/serde-1.0.195/",
      "indexed": false
    },
    {
      "name": "tokio",
      "root": "/home/user/.cargo/registry/src/index.crates.io-6f17d22bba15001f/tokio-1.35.1/",
      "indexed": true
    }
  ],
  "total": 2
}
```

**Tips:**

- Libraries with `"indexed": false` support symbol navigation (LSP + tree-sitter)
  but not `search_by_description`. Set `auto_index = true` under `[libraries]` in `.codescout/project.toml` so that registering a library, or a `search_by_description` over it, starts its index in the background.
- The registry is stored in `.codescout/libraries.json`. You can inspect it
  directly if you need to edit or remove an entry.

---
## Indexing a Library for Semantic Search

Once a library is registered (via `workspace(action: register_library)` or auto-discovery), its
semantic index is built in the background when `.codescout/project.toml` sets the following and the
library is registered or searched with `search_by_description`:

```toml
[libraries]
auto_index = true
```

After indexing, `search_by_description` with a `lib:<name>` scope (for example `lib:tokio`) searches
within that library.

A library that is not registered is refused with a message that names `workspace(action: libraries)`.
A registered library that is not indexed is refused too: with `auto_index = true` the search starts the
build and says so (`workspace(action: libraries)` shows `indexed` when it is done); without it the
refusal names `[libraries] auto_index = true` in `.codescout/project.toml`.
An empty page therefore means the indexed library has no match, not that the index is missing.

**Tips:**

- Only index libraries you actively need to search semantically. LSP symbol
  navigation (`symbols`, `symbols`) works without indexing.
- Indexing a large library (e.g. `tokio`) may take a few minutes on the first
  run. The library path is shown in `workspace(action: libraries)` output.
