---
kind: entry
status: fixed
title: 'Onboarding writes a hosted embedding model nobody chose: first() instead of recommended, so a remote-only build gets openai:text-embedding-3-small'
anchors:
- src/hardware.rs sha256:1ca23f3df868458d78db8061a17512f2ce0476db068a6d926cfe2906f14bd008
- src/tools/onboarding.rs sha256:eaeaafa856f222071b7d76fb05fea76a3edd4549c5c705b399503ea3065aa72d
closed: 2026-12-01
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-01 open -> landed codescout:anonymous'
- '2026-12-01 landed -> fixed codescout:anonymous'
severity: high
status_since: 2026-12-01
---

**Summary:** On a default build (features `remote-embed`, `http`) with no Ollama, `onboarding()` writes `[embeddings] model = "openai:text-embedding-3-small"` into the new `.codescout/project.toml`. The option marked `recommended` is another one ("External server"). The user is not asked. Code indexing reads the same field, so the choice covers code as well as memories.

**Symptom (verbatim, `project.toml` of a fresh repository):**

```
[embeddings]
model = "openai:text-embedding-3-small"
```

The prompt of the same call lists that option with `"available": false, "recommended": false` and `"reason": "... your code is sent to OpenAI"`.

**Reproduction:** HEAD `f52d89b11`, installed binary `cfdc0d911`. Fresh git repository with one `Cargo.toml` and `src/lib.rs`, empty HOME, `codescout start --project <repo>`, then `onboarding({})` over MCP stdio. Before the call `workspace(status)` reports `local:AllMiniLML6V2Q`, source `default`.

**Root cause:** `perform_full_onboarding` (`src/tools/onboarding.rs:1838`) takes `model_options.first()`, with the comment "The recommended entry". In `model_options_for` (`src/hardware.rs:183`) a remote-only build pushes "OpenAI API" first (`recommended: false`) and "External server" second (`recommended: nothing_leads_yet`). First is not recommended in this branch. `merge_embed_config` (`src/retrieval/config.rs:692`) reads `[embeddings].model` for the index too.

**Evidence:** `RemoteEmbedder/openai` (`crates/codescout-embed/src/remote.rs:330`) falls back to `OPENAI_API_KEY`. With that variable set, which is common, the next index build or memory write can send text to OpenAI without a choice by the user. NOT run: no request was sent to OpenAI; this step is from reading.

**Tests:** `model_options_exactly_one_recommended` counts recommended entries and does not check that the first one is it. `onboarding_writes_recommended_model_to_config` (`src/tools/run_command/tests.rs:9177`) asserts only `contains("model = ")`, so it passes in the broken world.

**Fix:** `55191f0f6` (`experiments`). `recommended_option()` in `src/hardware.rs` takes the entry marked `recommended`; `perform_full_onboarding` uses it. In a remote-only build without Ollama that entry is the external server, so `[embeddings]` gets `model = "nomic-embed-text"` and no `url`. A bare model name with no url selects the local backend (`backend_is_local`), so that build refuses with the named remedy `[embeddings].url`; it sends nothing to a hosted service. Not run end to end: no onboarding on a remote-only binary.

**Tests added:** `hardware::tests::onboarding_takes_the_recommended_entry_and_never_a_hosted_model_by_position`. With `recommended_option` changed to `.first()` it fails. `onboarding_writes_recommended_model_to_config` (`src/tools/run_command/tests.rs:9177`) still asserts only `contains("model = ")`; it was not changed.

**Resume:** run onboarding once on a remote-only build to see the written `project.toml` and the refusal; then `close … fixed`. Open: the onboarding prompt may still present the external server without asking for its url.

## Fix provenance

- **SHA:** `55191f0f68435edf6f8064eaac5caf73cd6a1008` (`experiments`)
- **patch-id:** `864c1586ea5bb40f6445e9f1ad38fc976357962d`

## Closed

Reproduced end to end on a remote-only build (default features, no local-embed), empty HOME: onboarding wrote model = "nomic-embed-text" with no url. With OPENAI_API_KEY set and an empty environment, codescout index refused: could not build the nomic-embed-text embedder, remedy: set [embeddings].url. No request left the machine. Fix 55191f0f6. Not part of this bug: the onboarding prompt may still present the external server without asking for its url.
