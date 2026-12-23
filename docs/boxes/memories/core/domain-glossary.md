---
kind: entry
status: in-force
title: Domain glossary
anchors:
- src/tools/output.rs sha256:6630f22cab5214e5dd95d9a7e23eb6c13af3525b3ff9f7f3db49e7fd62cadf67
- docs/PROGRESSIVE_DISCOVERABILITY.md sha256:3bb2521e9e18f622d510b0f98cccaca536326332041c9912837922f044b830e3
- src/tools/mod.rs sha256:7f6adf0140aeb3cf7e9298d661b190c545eba961be19b28c38500ba592fb7313
- CLAUDE.md sha256:e6cc951cd4d3d397f4017611fee0e68d66b390b5f1dde71cda0711b722947dc4
- src/tools/output_buffer.rs sha256:35967c134d3b8a19ef7892debb95996ed943b49df785f936361b01ce6f281de9
- src/lsp/ops.rs sha256:1eaae78f9a2ccb41ac95763bb6d4c08ebbe62ee9bc3a66a460c5790f831dcef4
- src/tools/section_coverage.rs sha256:bed7385025dae418150bdd82a8e4bc1a71345e5e9a32dc3fefaae6f36bc598ab
- src/library/auto_register.rs sha256:9a9818a2c91ce9a16f175b9e9b667252da184bb8ae978b7c9c0e8a4a9ad29c56
- Cargo.toml sha256:e0510ff99b0d15ff975c64570a6c0831cb2df6fcc3f910be2bd96c0729a00858
- src/memory/classify.rs sha256:d187d8a8cf382397b616ab8470b69bd2764f1d0700b4aece700edf7a109ecb9c
- src/workspace.rs sha256:938250be89b91b0a440c88695df6f54087723a2beaf99de82621044bb3c62481
- src/library/scope.rs sha256:0b2f5825f5245b2c968e8ca2158a13bcce10457fd4e5fa74a5ce7db435aa843f
- src/server.rs sha256:0f9156cc33f8d6d73bf42afdbf6ed6331688110bf41a9c3127181aae3c461a1a
- src/memory/anchors.rs sha256:7fcc2be6234d0fc8b90d54961f5a1ed57791ea91e1b6dc1f732f877ba9b6d76e
- src/prompts/README.md sha256:9693ec72acb349e320606d04484882f09e6df68bf38a82d02c3871d6c3ca15e1
created: 2026-12-21
entry_kind: memory
log:
- '2026-12-21 in-force created codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-23 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
revisit_by: 2027-03-21
status_since: 2026-12-23
---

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

## Reaffirmed

2026-12-21: Repointed moved memory-topic citations in CLAUDE.md, docs/RELEASE.md, and src/prompts/README.md to [[...]] box links; no rule or fact in this entry changed.

2026-12-23: Audited `src/server.rs` (`8249fff13` Codex foreground timeout guard, `de6f615ee`/`ec3fc013c` agy `_meta` conversation id), `src/prompts/README.md` (`d3d878939`), and `CLAUDE.md` (`2b196ea73`, `24c33dd32`): all glossary terms and contracts hold.
