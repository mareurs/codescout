---
kind: entry
status: accepted
title: 'local-embed is opt-in: the ONNX backends stay out of the default feature set'
anchors:
- tests/feature_lanes.rs#the_onnx_backends_are_opt_in_not_default sha256:251150b95f95d2e2227703527f61846294f378ad08064528d9d0ac2b392d9afd
- src/config/project.rs#default_embed_model sha256:0f2fe7045a988e2d53a400275a2904b763f51c895b0242246db36417f8469e6e
- src/retrieval/client.rs#RetrievalClient/build_embedder sha256:b58f782d10fea02c2db83442b8466b2d5c58e782f5f688d4ba47fb36a7a19b1f
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-23 accepted confirmed codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-25 accepted confirmed codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-12-20 accepted confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
source: migrated from docs/adrs/2026-11-08-local-embed-is-opt-in.md on 2026-11-23
status_since: 2026-12-20
---

**Decision:** The ONNX backends are opt-in: `local-embed` (and its runtime-loaded twin `local-embed-dynamic`, mutually exclusive with it) is not in the default feature set; `default_embed_model()` stays `local:AllMiniLML6V2Q`, so a default build with no embedding endpoint configured fails at index time with a recoverable error whose hint names both ways out.

**Scope:** The cargo feature set of the root crate and what a default build does with the default embedding model. Not covered: a build that enables `local-embed` or `local-embed-dynamic`, where the default model builds in process; a project with `[embeddings].url` or `CODESCOUT_EMBEDDER_URL` set, which embeds over HTTP; prebuilt binaries, which this repository does not publish.

**Context:** Decided 2026-11-08; it reverses the 2026-09-17 ruling that put `local-embed` into `default` (commit `87e434dd4`, recorded in `docs/issues/archive/2026-09-17-the-default-build-cannot-run-the-default-embedding-model.md`). Before 2026-09-17 a default build could not construct its own default model and failed with a message that named, as its remedy, the model it had just refused; the 2026-09-17 ruling fixed that, at a price: `cargo rb` lost its lean build, `scripts/build-windows.sh` had to hand-list the default set, because `ort` publishes no prebuilt for `x86_64-pc-windows-gnu`, and the gate exported `CODESCOUT_SKIP_ONNX_TESTS=1`, so two weight tests passed while skipped. Measured on 2026-11-08: a stripped release binary was 42,262,960 bytes (40.3 MiB) without `local-embed` and 64,857,688 bytes (61.9 MiB) with it, 53% more, with `ort_sys` the largest share. The documented default path is the lite stack, which embeds over HTTP; the manual presents `local-embed` for air-gapped machines. The user chose on 2026-11-08 to keep `default_embed_model()` as `local:AllMiniLML6V2Q`.

**What no longer holds:** The 2026-11-08 text gave `default` as `["remote-embed", "http", "librarian"]`. Commit `f383136a7` (2026-11-11) removed the `librarian` feature: the embedded librarian is compiled into every build, including `--no-default-features`. `default` is `["remote-embed", "http"]` (`Cargo.toml:209`). The decision is unchanged.

**Alternatives considered:**
- Keep `local-embed` in `default` (the 2026-09-17 state). Lost: 21.6 MiB (53%) more for every build, a hand-maintained Windows feature list, and a gate that passed two tests while skipping them.
- A lean default with a remote default model. Lost: the user chose to keep the local default model, and a remote default still needs a URL, so there is still no zero-config path.
- A lean default with a silent failure (semantic search reports itself unavailable and `index` succeeds without embeddings). Not chosen: it hides a misconfiguration that is cheap to fix, and it is a larger change.

**Consequences:** Now easier: a plain `cargo build` or `cargo install` is 21.6 MiB smaller and compiles no ONNX Runtime; `cargo rb` is lean; `scripts/build-windows.sh` takes cargo's default plus `local-embed-dynamic` and follows later changes to `default`; no lane the gate runs passes a weight test while skipping it. Now harder: a default build has no zero-config path, and a project with no `[embeddings]` config cannot index until the operator acts; with `url` set and no `model`, codescout sends the bare default name (`AllMiniLML6V2Q`) to the server, so the documented Ollama route names `model = "ollama:nomic-embed-text"`; no gate lane runs the ONNX tests (clippy compiles the feature, and CI's `local-embed` matrix entry runs them).

**Change scenarios absorbed:** A one-word edit that re-adds `local-embed` to `default` reds a test instead of silently turning off the lean lanes' coverage of the failure contract. A Windows-gnu build after a change of `default` needs no edit of the build script.

**Revisit-when:** A zero-config path becomes a requirement again, for example if codescout ships prebuilt binaries (a prebuilt with `local-embed` then removes the cost without changing the default of source builds). `ort` publishes a prebuilt for `x86_64-pc-windows-gnu` and the EDR blocking of the ONNX build script is resolved. The 21.6 MiB stops mattering to the deployments that build from source.

**Evidence:** As of 2026-11-23:
- `Cargo.toml:209`: `default = ["remote-embed", "http"]`, with the account in the comment above it; `local-embed` at `:232` and `local-embed-dynamic` at `:235` are separate features.
- `tests/feature_lanes.rs:688-719` (`the_onnx_backends_are_opt_in_not_default`): reads the manifest's `[features]`, checks that both features are still declared and that the default closure contains its seed, and reds if either ONNX feature is in the default closure.
- `src/config/project.rs:774-776` (`default_embed_model`): `"local:AllMiniLML6V2Q"`.
- `src/retrieval/client.rs:313-349` (`RetrievalClient::build_embedder`): with no URL, a failed construction becomes a `RecoverableError` whose hint names `[embeddings].url` (or `CODESCOUT_EMBEDDER_URL`) and `--features local-embed`; `:753` (`a_default_build_fails_on_the_default_model_with_both_remedies`), compiled only without a local backend, pins the class and both remedies.
- `scripts/gate.sh:167-171`: the skip export is gone, with its history; `scripts/build-windows.sh:88` and `:111`: cargo's default plus `--features "local-embed-dynamic"`.

**Confidence basis:** High: the size difference was measured on stripped release binaries, the failure was reproduced end to end with a lean binary in a clean environment, and both halves are pinned by tests.

## Reaffirmed

2026-11-23: The anchored code changed only in a comment or a message that cited a moved `docs/adrs/` path; commit 595199368 repointed that citation to the adr box. The decision, and the code it rests on, are unchanged; the anchors are re-hashed.

2026-11-25: The anchored code changed only in a comment or message that cites this decision: the citation was repointed to docs/boxes/knowledge/adr/ in the box migration (a15dcd567). The decision holds.

2026-12-20: Checked at the bytes. The decision holds. `build_embedder` changed in one line: `RecoverableError` is named by its new module path, `crate::error` (74e0df1a6). `default` is `["remote-embed", "http"]` (`Cargo.toml:208`), and `default_embed_model` and the opt-in test are unchanged.
