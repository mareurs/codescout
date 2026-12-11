# Symbol Navigation

These eight tools give you IDE-grade code navigation backed by the Language
Server Protocol. They understand code structure — symbols, definitions,
references, types — not just bytes and lines.

**Supported languages:** Rust, Python, TypeScript, JavaScript, TSX, JSX, Go,
Java, Kotlin, C, C++, C#, Ruby.

All symbol navigation tools require an LSP server for the target language. If
the LSP server is not running or is still indexing, some tools fall back to
tree-sitter for basic results.

**Scope parameter:** `symbols` and `references` accept an optional `scope` string to search library code as well as project code. See [Library Navigation](library-navigation.md) for the full scope reference.

### Workspace project scoping

In a [multi-project workspace](../concepts/multi-project-workspace.md), the symbol
tools have **no `project` parameter**. Scope them with `path`, which resolves
against the active project:

```json
{ "tool": "symbols", "arguments": { "name": "UserService", "path": "backend/src" } }
```

To resolve a single call against a different workspace root entirely, pass
`workspace` with an absolute path — that pins one call without changing the
server's active project, which `workspace(action="activate")` does process-wide:

```json
{ "tool": "symbols", "arguments": { "name": "UserService", "workspace": "/abs/path/to/backend" } }
```

`scope` is a different axis and is not a project selector: it chooses project vs
library code (`project` | `libraries` | `all` | `lib:<name>`). The tools that do
take a project selector are `search_by_description` and `memory`, and the parameter
there is `project_id`.

> **See also:** [Tool Selection](../concepts/tool-selection.md) — when to reach
> for symbol tools vs semantic search vs text search. [Progressive Disclosure](../concepts/progressive-disclosure.md) — how `detail_level` controls output volume for these tools.

---

## `symbols`

**Purpose:** Return the symbol tree (functions, classes, methods, structs, etc.)
for a file, directory, or glob pattern. Use this to orient yourself before
reading or editing.

**Parameters:**

| Name | Type | Required | Default | Description |
|------|------|----------|---------|-------------|
| `path` | string | no | project root | File, directory, or glob pattern (e.g. `src/**/*.rs`) |
| `depth` | integer | no | 1 | Depth of children to include (0 = top-level names only, 1 = direct children) |
| `detail_level` | string | no | exploring | `"full"` activates focused mode with symbol bodies |
| `offset` | integer | no | 0 | Skip this many files (focused mode pagination) |
| `limit` | integer | no | 50 | Max files per page |

**Example — outline a single file:**

```json
{
  "tool": "symbols",
  "arguments": {
    "path": "src/auth/middleware.rs"
  }
}
```

**Output (exploring mode):**

```json
{
  "file": "src/auth/middleware.rs",
  "symbols": [
    { "name": "AuthMiddleware", "kind": "Struct", "start_line": 12, "end_line": 18 },
    { "name": "new",            "kind": "Function", "start_line": 21, "end_line": 28 },
    { "name": "handle",         "kind": "Function", "start_line": 31, "end_line": 74 },
    { "name": "verify_token",   "kind": "Function", "start_line": 77, "end_line": 102 }
  ]
}
```

**Output (focused mode — `detail_level: "full"`):**

Same structure, but each symbol includes a `"body"` field with the source lines
from `start_line` to `end_line`.

**Example — overview of a directory:**

```json
{
  "tool": "symbols",
  "arguments": {
    "path": "src/handlers/"
  }
}
```

Returns one entry per file in the directory, each with its symbol list. At the
project root (`.`), walks the entire source tree recursively.

**Example — glob across multiple files:**

```json
{
  "tool": "symbols",
  "arguments": {
    "path": "src/**/*.py",
    "depth": 0
  }
}
```

With `depth: 0`, returns only top-level symbol names, which is useful for a
very high-level map without the per-method detail.

A glob that names a registered worktree under a hidden directory starts its
search in that worktree. For example, `.worktrees/feature/src/*.rs` uses that
worktree's files and language server. Broad globs follow the project's hidden
directory rules.

**Tips:**

- Use this before reading or editing. Two tokens spent on the map saves dozens
  spent re-reading the wrong file.
- When the result overflows, the response includes an `overflow` object with
  a hint. Narrow with a more specific path or glob.
- For deep class hierarchies, increase `depth` to 2 or 3.
- Use `detail_level: "full"` only after you have identified the specific file
  you need — fetching bodies for an entire directory is expensive.

---

## `symbols`

**Purpose:** Find symbols by name pattern across the project or within a
specific file. Returns matching symbols with their location and, optionally,
their source body.

**Parameters:**

| Name | Type | Required | Default | Description |
|------|------|----------|---------|-------------|
| `name` | string | yes | — | Symbol name or substring (case-insensitive) |
| `path` | string | no | — | Restrict to this file or glob pattern |
| `include_body` | boolean | no | false | Include source body in results |
| `depth` | integer | no | 0 | Depth of children to include |
| `detail_level` | string | no | exploring | `"full"` for bodies and pagination |
| `offset` | integer | no | 0 | Skip this many results |
| `limit` | integer | no | 50 | Max results per page |

**Example — find a function anywhere in the project:**

```json
{
  "tool": "symbols",
  "arguments": {
    "name": "authenticate_user"
  }
}
```

**Output (exploring mode):**

```json
{
  "symbols": [
    {
      "name": "authenticate_user",
      "symbol": "AuthService/authenticate_user",
      "kind": "Function",
      "file": "src/auth/service.rs",
      "start_line": 44,
      "end_line": 89
    }
  ],
  "total": 1
}
```

**Example — find with body, restricted to one file:**

```json
{
  "tool": "symbols",
  "arguments": {
    "name": "authenticate_user",
    "path": "src/auth/service.rs",
    "include_body": true,
    "detail_level": "full"
  }
}
```

**Output (focused mode with body):**

```json
{
  "symbols": [
    {
      "name": "authenticate_user",
      "symbol": "AuthService/authenticate_user",
      "kind": "Function",
      "file": "src/auth/service.rs",
      "start_line": 44,
      "end_line": 89,
      "body": "pub fn authenticate_user(&self, credentials: Credentials) -> Result<Session> {\n    let user = self.user_store.find_by_email(&credentials.email)?;\n    ..."
    }
  ],
  "total": 1
}
```

**Example — find all test functions in test files:**

```json
{
  "tool": "symbols",
  "arguments": {
    "name": "test_",
    "path": "tests/**/*.rs"
  }
}
```

**Tips:**

- Pattern matching is case-insensitive substring matching. `"auth"` matches
  `AuthService`, `authenticate_user`, and `reauth_token`.
- Without `path`, uses `workspace/symbol` (one LSP request per
  language), which is fast. With `path`, uses per-file document
  symbols, which is slower but scoped.
- `symbol` in the result uses `/` as a separator for nested symbols, e.g.
  `AuthService/authenticate_user`. You need this value for
  `references`, `edit_code`, and related editing tools.
- Use `include_body: true` in the same call to avoid a separate read step when
  you already know the symbol name.

---

## `references`

**Purpose:** Find all locations in the codebase that reference (call, use,
import) a given symbol. This is the "find all usages" feature from your IDE.

**Parameters:**

| Name | Type | Required | Default | Description |
|------|------|----------|---------|-------------|
| `symbol` | string | yes | — | Symbol identifier, e.g. `"MyStruct/my_method"` |
| `path` | string | yes | — | File that contains the symbol definition |
| `detail_level` | string | no | exploring | `"full"` for pagination |
| `offset` | integer | no | 0 | Skip this many results |
| `limit` | integer | no | 50 | Max results per page |

**Example — find all callers of a method:**

```json
{
  "tool": "references",
  "arguments": {
    "symbol": "AuthService/authenticate_user",
    "path": "src/auth/service.rs"
  }
}
```

**Output (exploring mode):**

```json
{
  "references": [
    {
      "file": "src/handlers/login.rs",
      "line": 38,
      "column": 18,
      "context": "        let session = self.auth.authenticate_user(credentials)?;"
    },
    {
      "file": "src/handlers/api.rs",
      "line": 204,
      "column": 22,
      "context": "        auth_service.authenticate_user(req.credentials.clone())?;"
    },
    {
      "file": "tests/auth_integration.rs",
      "line": 91,
      "column": 12,
      "context": "    let result = service.authenticate_user(bad_creds);"
    }
  ],
  "total": 3
}
```

**Example — paginate a high-reference symbol:**

```json
{
  "tool": "references",
  "arguments": {
    "symbol": "Logger/log",
    "path": "src/logging.rs",
    "offset": 25,
    "limit": 25
  }
}
```

A capped result says so on the line under its count: `showing 25 of 389`, and the
`next_offset` to ask for. A file group that is cut reads `(7 of 49)`, the shown share of what
the file holds. A page is a slice of one order across files, so the pages do not overlap.
`detail_level` is not a parameter of `references`; the call is refused if it is sent.

**Tips:**

- Both `symbol` and `path` are required. The LSP needs to locate
  the symbol's definition position before it can find references.
- `symbol` must match the `symbol` value from a `symbols` result, not just the
  bare name. For a top-level function that is the function name itself (e.g.
  `"validate_token"`); for a method it is `"StructName/method_name"`.
- Each reference includes a `context` line showing the source at that location,
  so you can often determine the call pattern without reading the file.
- For symbols with many references (e.g. utility functions, common types),
  use `detail_level: "full"` with `offset`/`limit` pagination.

---

## `symbol_at`

**Purpose:** Inspect a symbol at a given position via LSP. Returns the symbol's
definition location(s) (`def`) and/or type information + doc comments (`hover`).
Pass the `fields` parameter to choose which queries to run; the default runs
both. When a definition lives outside the project root, the library is
auto-discovered and registered in `workspace(action: libraries)`.

**Parameters:**

| Name | Type | Required | Default | Description |
|------|------|----------|---------|-------------|
| `path` | string | yes | — | File path (relative or absolute) |
| `line` | integer | yes | — | 1-indexed line number |
| `col` | integer | no | — | 1-indexed column. Preferred when known — LSP-native, no identifier-mismatch risk |
| `identifier` | string | no | — | Optional identifier on the line to target (fallback when `col` not known) |
| `fields` | array of strings | no | `["def", "hover"]` | Which LSP queries to run. Allowed values: `"def"`, `"hover"` |

**Example — get both definition and hover info for a symbol on line 42:**

```json
{
  "tool": "symbol_at",
  "arguments": {
    "path": "src/tools/symbol.rs",
    "line": 42
  }
}
```

**Output:**

```json
{
  "def": {
    "definitions": [
      {
        "file": "src/lsp/symbols.rs",
        "line": 12,
        "end_line": 28,
        "context": "pub struct SymbolInfo {"
      }
    ],
    "from": "symbol.rs:42"
  },
  "hover": {
    "content": "pub struct SymbolInfo\n\nMetadata about a symbol returned by the LSP.",
    "location": "symbol.rs:42"
  }
}
```

When the definition is in a library (outside the project root), each entry in
`def.definitions` carries a `source` tag (e.g. `"lib:serde"`) and the library
is added to `workspace(action: libraries)`.

**Example — hover only:**

```json
{
  "tool": "symbol_at",
  "arguments": {
    "path": "src/tools/symbol.rs",
    "line": 55,
    "fields": ["hover"]
  }
}
```

**Tips:**

- Use `symbol_at` to quickly locate where a type, trait, or function is defined
  and to see its type signature in one round-trip.
- Pass `fields: ["def"]` when you only need the location, or
  `fields: ["hover"]` when you only need the type signature — saves an LSP
  round-trip.
- Supply `col` (1-indexed) when known for LSP-native targeting. Fall back to
  `identifier` to locate by name on the line; prefer `col` to avoid
  identifier-mismatch errors.
- When the definition is in an external library, set
  `auto_index = true` under `[libraries]` in `.codescout/project.toml` to enable `search_by_description` across it.
- For hover, if `content` is null, the language server has no information at
  that position — try adjusting `line`/`col` or supplying `identifier`.

---
