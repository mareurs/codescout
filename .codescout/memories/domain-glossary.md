# Workspace Domain Glossary

## Shared across all 5 language fixture libraries

| Term | Definition |
|---|---|
| `Searchable` | Interface/trait requiring `search_text() -> str/String` — the universal indexing contract across Java, Kotlin, Python, Rust, TypeScript fixtures |
| `Catalog<T>` | Generic container service for `Searchable` items; exposes `add`, `search` (substring filter on `search_text()`), and `stats` |
| `Book` | Primary domain entity: title, isbn, genre, copiesAvailable; used across all 5 fixture languages |
| `Genre` | Enum of book categories (Fiction, NonFiction, Science, History, Biography) with a humanizing `label()` method |
| `SearchResult` | Discriminated union / sealed class / enum with `Found`, `NotFound`, `Error` variants, in the Java, Kotlin, Rust and TypeScript fixtures (`extensions/Results.*`, `interfaces/types.ts`); the Python fixture has none (checked 2026-12-17) |
| `CatalogStats` | Value object returned by `Catalog.stats()` — totalItems + name (Python has no `CatalogStats`: it is the nested `Catalog.Stats`) |
| `AudioBook` | Appears in Python fixture only — extends Book + Playable mixin; the only class there that defines `search_text()` besides the `Searchable` ABC, and it does not inherit `Searchable` (`Catalog` takes it by shape) |

## codescout specific

| Term | Definition |
|---|---|
| `RecoverableError` | `isError: false` MCP error for expected input failures — sibling tool calls survive |
| `OutputGuard` | Enforces progressive disclosure: Exploring mode (compact, capped at 200) / Focused mode (full, paginated) |
| `ToolContext` | Per-call context carrying Agent, the LSP provider (`Arc<dyn LspProvider>`: `LspManager` in production, a mock in tests), output buffer, progress reporter, MCP peer, section read-coverage tracker, guide ledger, and the per-request `workspace_override` pin |
| `Agent` / `ActiveProject` | Project state holder (config, memory, write locking); tools call `with_project(|p| ...)` |
| `call_content()` | MCP entry point for tools — handles buffer routing; `call()` is the inner logic |
| `server_instructions` | MCP session-start injected prompt surface (built in `CodeScoutServer::from_parts_with_env` for each new server and rebuilt by `refresh_instructions` after project activation; no stored copy to version). A mid-conversation `/mcp` reconnect does NOT refresh it in the same conversation — the host composes `instructions` once (`src/prompts/README.md` § Versioning) |
| `onboarding_prompt` | The prompt `onboarding` returns for one project (two memories, questions for the user, the commit line); not stored |
| `librarian` | SQLite-backed artifact registry indexing markdown docs (specs, plans, ADRs, trackers) |

## codescout-embed specific

| Term | Definition |
|---|---|
| `Embedder` | Async trait: `dimensions()` + `embed(&[&str]) -> Vec<Embedding>` + `embed_query(&str)` |
| `RawChunk` | Pre-embedding text chunk with 1-indexed `start_line` / `end_line` provenance |
| `model_spec` | Full model identifier including prefix: `local:AllMiniLML6V2Q`, `ollama:<name>`, `openai:<name>` |
| `chunk_size` | In characters (not tokens); `floor(max_tokens × 0.85 × 3)` (`chunk_size_for_model`, `crates/codescout-embed/src/lib.rs:97`; the 0.85 × 3 rule lives in `ceiling::budget_chars_for_tokens`). **Local models are then CLAMPED to fastembed's real 512-token ceiling = 1305 chars** — the formula alone would over-chunk a large-context model against a hard cap. `ollama:` specs are not clamped. Pinned by `local_models_are_clamped_to_fastembeds_actual_token_ceiling` |

## Eval fixture specific (edit-eval-rust)

| Term | Definition |
|---|---|
| `EditCase` | One eval scenario: input JSON for `edit_code` + expected disk invariants + compiler expectation |
| `ContentInvariant` | Assertion that a file Contains or NotContains a needle string after the edit |
| `CompilerExpected` | `Builds` (fixture compiles after edit), `Breaks` (intentional compile failure) or `DontCare` |
| `Verdict` | Eval outcome — **seven** variants (`tests/e2e/eval_common/verdict.rs:2`): `Correct`, `Partial`, `CleanError`, `SilentWrong`, `Corrupt`, `Hung`, `Panic`. The three middle ones are the discriminating cases: `CleanError` is a refusal that reported itself, `SilentWrong` is the dangerous one, `Corrupt` is a damaged file. Verified 2026-08-31 |
