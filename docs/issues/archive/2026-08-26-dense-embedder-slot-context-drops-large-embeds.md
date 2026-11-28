---
status: fixed
opened: 2026-08-26
closed: 2026-08-26
severity: high
owner: marius
related: [docs/issues/2026-08-26-onnx-local-path-lacks-coderankembed.md]
tags: [embeddings, memory, silent-failure, retrieval]
kind: bug
unverified: "TRACKED 9e6043f4db849185 — Two residues, both deliberate: Fix step 3 (a startup probe of the effective per-request embed ceiling) is still ABSENT, so a misconfigured backend is still discovered at first oversized write rather than at connect. And the 8 already-lost memories are now DETECTED but not yet re-written — the repair is named in the verify hint, not performed."
---

# BUG: oversized dense-embed payloads are dropped silently — memory writes report `ok` with no vector

## Summary

A memory or chunk whose text exceeds the dense embedder's per-request token
ceiling gets an HTTP 400 from llama-server. `cross_embed_memory` propagates the
error, but its **caller downgrades it to a warning and still returns
`status: "ok"`** — so the markdown lands on disk while the vector never reaches
the semantic store. The memory is then invisible to `recall` forever, and
nothing marks it as needing repair.

Imported from GitHub issue #15 (reporter: mic-urs, 2026-08-20), including the
reporter's own follow-up correction, which inverts the prescribed fix.

## Symptom (Effect)

The write succeeds. The only trace is a non-fatal warning in the response:

```
"cross-embed failed: dense openai status"
"semantic anchor creation failed: dense openai status"
```

The warning names neither the payload size nor the HTTP body, so it is not
self-diagnosing. Reporter's direct probe against the running server:

```json
POST /v1/embeddings  (~4.5KB input)
HTTP 400 {"error":{"code":400,"message":"input (1682 tokens) is larger than the max context size (1024 tokens). skipping","type":"exceed_context_size_error"}}
```

## Reproduction

1. Point `CODESCOUT_EMBED_URL` at a llama-server started with
   `--ctx-size 8192 --parallel 8` (the CPU-stack default → 1024 tokens/slot).
2. `memory(action="write", topic="big", content=<~4KB of prose>)`.
3. Observe `status: "ok"` with a `cross-embed failed` warning.
4. `memory(action="recall", query=<a phrase unique to that content>)` — no hit.

## Environment

- codescout `experiments`, build 2026-08-19 (reporter) — mechanism re-verified
  at `d5ed4d6f` on 2026-08-26.
- `CODESCOUT_VECTOR_BACKEND=sqlite-vec`; dense = llama-server CPU
  (`CodeRankEmbed-Q4_K_M.gguf`), ports 48081 / 48083 / 48084.

## Root cause
### 2026-08-26 — the reporter is on AllMiniLM LOCAL, and that inverts the symptom

The reporter's backend is the **local ONNX path (AllMiniLM-L6-v2)**, not
llama-server. That matters more than a config detail, because the two backends
fail in opposite directions on the same input, and this file was written against
only one of them.

**On the local path there is no error at all.** `LocalEmbedder::embed`
(`crates/codescout-embed/src/local.rs:263-274`) calls fastembed's
`model.embed(owned, None)`, and fastembed **truncates**. Already measured, link
by link, in `docs/issues/archive/2026-08-11-chunk-size-for-model-dead-on-production-path.md`
§ *2026-08-14 — the truncation question, measured*:

| Link | Value |
|---|---|
| codescout never calls `with_max_length` | `local.rs:153` |
| fastembed's `DEFAULT_MAX_LENGTH` | 512 |
| clamped against the tokenizer's `model_max_length` | 512 |
| the truncation itself | `with_truncation(Some(TruncationParams{…}))` — **truncates, does not error** |

Effective ceiling: **512 tokens ≈ 2000 chars**, and overflow is discarded
silently. So on the reporter's stack an oversized memory does not fail — it
succeeds, with a vector computed from only its opening fraction.

**That is worse than what this file describes.** The llama-server path at least
emits a `cross-embed failed` warning; the local path emits nothing, returns `ok`,
and stores a plausible-but-wrong vector. `local.rs`'s own doc comment already
warns about "plausible but silently wrong vectors" for a different reason
(wrong-model weights in a `local-dir:`); this is the same hazard reached by size.

Exposure, measured on this repo 2026-08-26: **19 of 23 memories exceed ~2000
chars.** The largest (`test-design-discipline.md`, 19 314 chars) is ~10× the
ceiling, so roughly 90% of it would never reach its vector.

### Live reproduction on THIS host (llama-server / CodeRankEmbed)

Posting each real memory file to the running embedder, 2026-08-26:

```
 19314 chars  FAIL HTTP 500: input is too large to process. increase the physical batch size   test-design-discipline.md
 16212 chars  OK embedded                                                                      eval-design.md
 ... all 18 smaller memories OK
```

So one real memory in this project **cannot be embedded on this host right now**.
`memory(action="write")` on it returns `status: "ok"` with a `cross-embed failed`
warning and no vector — the bug, reproduced, not inferred.

Note the boundary for real prose (between 16 212 and 19 314 chars) sits far above
the 8000-8250 chars measured with a repeated-character payload; `x`-runs tokenize
much less efficiently than English. **Do not use the synthetic number as the
operational limit.**

### Not evidence, recorded so it is not mistaken for evidence

The semantic memory store currently holds **1 item of 23** (`gotchas`, which
embeds fine). That is *not* a symptom of this bug — it is legacy-migration state:
activation still reports `legacy_semantic_index: .codescout/embeddings/project.db`
with a `codescout migrate-memories` hint. Do not cite the 1-of-23 as data loss
from truncation.

Two independent mechanisms, both read from the code on 2026-08-26 (the HTTP 400
itself was measured by the reporter, not by this session):

1. **No segmentation.** `src/tools/memory/mod.rs:340-371` — `cross_embed_memory`
   calls `embed_document(content)` on the *whole* content in one request. There
   is no chunk/segment/pool step, so payload size is bounded only by what the
   caller happens to write. `inferred from src/tools/memory/mod.rs:358 — not
   measured at runtime this session.`
2. **The failure is swallowed.** `src/tools/memory/mod.rs:735-737`:
   ```rust
   if let Err(e) = cross_embed_memory(ctx, topic, content).await {
       warnings.push(format!("cross-embed failed: {e}"));
   ```
   The `Result` becomes a warning string; the tool still returns `ok`. The
   `{e}` rendering drops the HTTP response body, which is where
   `exceed_context_size_error` and the real token counts live.

### The ceiling is the model's, not the config's — this inverts the fix

The reporter's follow-up comment (2026-08-20) is the load-bearing correction and
the reason a config-only fix must not be shipped:

> After recreating the dense container with `--ctx-size 65536 --parallel 8`
> (8192/slot), a 3000-token payload still fails with `max context size (2048
> tokens)` — the real ceiling is the model's own training context
> (CodeRankEmbed `n_ctx_train` = 2048), which llama.cpp enforces regardless of
> `--ctx-size`.

So `ctx_size / parallel` is only the *first* ceiling. Raising it lifts the
practical limit from 1024 to 2048 tokens and no further. **No server
configuration can push past `n_ctx_train`** — segmentation in codescout is the
only fix that actually closes the hole. This is exactly the CLAUDE.md
"run the reproduction before reading the fix plan" case: the issue's own first
suggested fix (raise `--ctx-size`) would have shipped a partial fix that reads
as a complete one.

## Evidence

### Live call site (`src/tools/memory/mod.rs`, grep 2026-08-26)

```
340: async fn cross_embed_memory(ctx: &ToolContext, topic: &str, content: &str) -> anyhow::Result<()>
735: if let Err(e) = cross_embed_memory(ctx, topic, content).await {
737: warnings.push(format!("cross-embed failed: {e}"));
```

### Body of the embed call (`symbols include_body`, 2026-08-26)

```rust
let dense = ctx.agent.memory_embedder().await?
    .embed_document(content)   // whole content, one request, no segmentation
    .await?;
```

## Hypotheses tried

1. **Hypothesis:** raising `--ctx-size` fixes it.
   **Test:** reporter recreated the container at `--ctx-size 65536 --parallel 8`
   (8192/slot) and re-sent a 3000-token payload.
   **Verdict:** rejected — still HTTP 400, now naming a 2048-token ceiling.
   `n_ctx_train` is enforced independently of `--ctx-size`.
   **Evidence:** GitHub #15 comment 5354817007.
2. **Hypothesis:** the caller surfaces the failure loudly enough to notice.
   **Verdict:** rejected — `src/tools/memory/mod.rs:735-737` downgrades it to a
   warning and the envelope still says `ok`.

## Fix
### Segmentation shipped 2026-08-26 — core fix done, step 4 still open

- **SHA:** `26feb1aa` (`experiments`)
- **patch-id:** `97a8127b4e761e065a2a8090107473f9a1186082`

`fix(memory): segment and mean-pool oversized memory embeds instead of losing
them`. Both call sites (`cross_embed_memory` **and** `create_semantic_anchors`,
which re-upserts the same point id and would otherwise have overwritten a good
pooled vector with a truncated one) now segment on a budget from
`chunk_size_for_model(&model_spec)`, embed each segment, mean-pool, and
re-normalise.

**This closes the silent-truncation case too, without needing the "make the
truncating backend complain" item.** Segmenting to 652 chars (~217 tokens) for
AllMiniLM keeps every request under fastembed's 512-token default, so truncation
never triggers. That item stays worth doing as defence-in-depth — if a budget is
ever wrong for some model, the local path would still lose the overflow in
silence — but it is no longer a prerequisite.

**Verified against the real embedder, not fixtures.** `test-design-discipline.md`
(19 314 chars), the one memory in this repo that cannot be embedded today:

```
whole content        -> HTTP 500 input is too large to process
segment 1  5170 chars -> OK          concatenation == original: byte-exact
segment 2  5184 chars -> OK          pooled vector: dim 768, L2 = 1.0
segment 3  5137 chars -> OK
segment 4  3823 chars -> OK
```

Gate: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test` →
4483 passed, 0 failed, 46 ignored.

**Still open — Fix step 4, the repair path.** Segmentation fixes every *future*
write. It does **nothing** for memories already on disk without a vector, or
already stored with a truncated one — and those are invisible by construction:
a missing vector cannot be found by `recall`, and a truncated vector looks
perfectly healthy. Nothing in this commit re-embeds them. That needs a migration
that keys off "has no vector / was written before this SHA" rather than off the
old naming convention, and it is the only reason this bug is not archived.

### Step 4 answered 2026-08-26 — and the paragraph above is wrong about it

- **SHA:** `899ced3b` (detector) + `6f6d2023` (bucket scoping + hint), both `experiments`
- **patch-id:** `4969b35b3c7aa9890dffbebeb6690a35392ded44`, `f9c5fa11c54019b888463aefd1fd70f8f30f0c4f`

The prescription above — *"a migration that keys off `has no vector / was written before
this SHA`"* — cannot work, and the reason is the bug itself. `cross_embed_memory` is
best-effort and non-fatal (`src/tools/memory/mod.rs:871-877`): a failed embed logs a
warning, the markdown write proceeds, and **no point is ever created**. There is no vector
to key off, because there is no row. The damage leaves no trace in the store, so every
store-side instrument is blind to it by construction.

That includes the one anyone would reach for. `reembed_memories_in_place`
(`src/migrate/memories.rs:203`) already exists and already does the blanket re-derive this
file asks for — it *"takes no argument describing what changed: it just re-derives every
vector from current config"* — but it enumerates via `store.list()`. Run against this repo
it would have re-embedded 17 memories that were already fine, recovered none of the 8 that
were lost, and reported success throughout.

**So the check runs against disk**, via `MemoryStore::list` — the writer's own walk — and
is folded into `index(action="verify")` as a `memories` block. Live output, 2026-08-26 at
`6f6d2023`:

```json
"memories": {
  "on_disk": 23, "in_store": 17,
  "missing_count": 8,
  "missing_sample": ["cargo-test-lib-skips-integration", "domain-glossary",
                     "eval-design", "language-patterns", "onboarding",
                     "project-overview", "research/agent-memory-frameworks",
                     "system-prompt"],
  "orphan_count": 2,
  "orphan_sample": ["prompt-tdd-skill-eval-confounds", "zz-probe-delete-me"]
}
```

**8 of 23 memories were undiscoverable via `recall`** — `eval-design` at 31 KB among them
— and nothing on any surface said so. That is the measurement this bug never took.

The repair is `memory(action='write')` with each one's current content, named in the hint.
Deliberately not a bespoke "embed the missing ones" path: re-writing through the normal
path inherits segmentation and mean-pooling (`26feb1aa`) and anchor seeding, where a
dedicated repair would have to re-derive `bucket` and the UUIDv5 `point_id` from
`(project_id, bucket, title)` and would write **duplicate** points on any divergence.

**Two defects in the first cut, both found by RELEASE.md's live-output read and neither by
the 8 tests that shipped with it** — recorded because the pattern is the reusable part:

1. Orphan detection flagged a real `preferences`-bucket memory, which has no disk file *by
   design* — `memory(action="remember")` upserts straight to the store
   (`src/tools/memory/mod.rs:1044`). A warning no action could ever clear, on a report
   meant to be read routinely. Fixed by scoping the store side to the `structured` bucket,
   the twin of the shared-only rule already documented on the disk side.
2. `parts.join(" ")` ran the two clauses together — `… system-prompt 3 point(s) have no
   file` — so a memory name read as carrying a number. All three hint assertions were
   `contains(...)`, which passes at any separator.

Also unchanged: step 3 (a startup probe reporting the effective per-request
ceiling) is still absent, so a misconfigured backend is still discovered at first
oversized write rather than at connect.
### Revised 2026-08-26 — two backends, two failure modes, one fix and one extra

The plan below was written for a backend that *errors*. The reporter's backend
*truncates*. Segmentation (step 2) fixes both and remains the core fix — but a
truncating backend needs one thing the plan does not have:

- **A truncating backend must be made to complain.** No amount of error handling
  helps when the transport returns `200 OK` with a short-changed vector.
  `local.rs:153` never calls `with_max_length`, so fastembed applies its 512
  default and truncates in silence. Either pass an explicit max and pre-check the
  token count against it, or tokenize first and refuse/segment above the ceiling.
  Until then, oversized memories on the local path are **undetectable from any
  codescout surface** — no warning, no `skipped` entry, no failed write.
- **The segment budget is per-backend and must be discovered, not assumed.**
  Measured: ~512 tokens for AllMiniLM local, ~2048 for CodeRankEmbed. Hardcoding
  either is how `chunk_size_for_model` became dead code
  (`docs/issues/archive/2026-08-11-chunk-size-for-model-dead-on-production-path.md`) —
  and CLAUDE.md cites that same measurement as a case where the prescribed fix
  direction *inverted* on contact with the real ceiling. Read the ceiling from the
  embedder, or make it configurable with a per-model default.
- **Two "max length" values exist for AllMiniLM and both are real**:
  `model_max_length: 512` (hard truncation, what fastembed reads) and
  `max_seq_length: 256` (the sentence-transformers tuned regime). Segmenting to
  512 is correct for *data loss*; it still sits above the tuned regime, so
  retrieval quality between 256 and 512 tokens is a separate open question, not
  something this fix closes.

Step 1 (lift the HTTP body) shipped in `67c548b9` / `5f8c42ec` and helps the
erroring backend only. **It does nothing for the local path**, which has no error
to attach a body to — worth stating plainly so the shipped work is not mistaken
for a fix of the reporter's actual symptom.
### Progress 2026-08-26 — code-index surface fixed, memory surface still open

**Fixed: the code-index surface**, which re-triage showed was the severe one.
`flush_pending` (`src/retrieval/sync.rs`) no longer aborts the index walk when a
batch fails. It retries chunk-by-chunk to isolate the unembeddable payload,
stores everything that does embed, and reports the rest via a new `skipped`
channel threaded through `stream_index` → `SyncReport.skipped` → the `index`
tool's status `detail`, which now reads `INDEX INCOMPLETE` with a sample. A
minimal `"ok"` probe separates "one oversized chunk" (skip and continue) from
"embedder down" (still abort loudly) — the two are indistinguishable from
"every chunk in this batch failed" alone, and they need opposite handling.

Regression tests in `src/retrieval/sync.rs`:

- `one_oversized_chunk_is_skipped_and_the_rest_of_the_walk_still_indexes` —
  uses a `CeilingEmbedder` that fails the *whole batch* when any member is
  oversized (the granularity `POST /v1/embeddings` actually has). Asserts
  **conservation** against a healthy-embedder control run: `added + skipped`
  must equal the tree's true chunk count, so nothing can vanish silently.
- `a_dead_embedder_aborts_instead_of_skipping_every_chunk` — pins the probe, so
  a future "just swallow the error" simplification cannot turn an outage into a
  successful empty sync.

**Still open: the memory surface.** `cross_embed_memory` still embeds whole
content in one request with no segmentation, and its caller at
`src/tools/memory/mod.rs:735-737` still downgrades the failure to a warning while
returning `status: "ok"`. Fix steps 1 (attach the HTTP body), 2 (segment and
mean-pool), 3 (startup probe) and 4 (repair path for already-vectorless
memories) are all outstanding. **The workaround below still applies.**

Gate: `cargo fmt`, `cargo clippy --all-targets -- -D warnings` (also with
`--features dashboard`), `cargo test` → 4470 passed, 0 failed, 46 ignored.

**Fix provenance (partial fix — this bug stays open for the memory surface):**

- **SHA:** `a5f8e5ad` (`experiments`)
- **patch-id:** `f248f9e159cf60f848ddf487182f3dc3125ba21b`

`fix(retrieval): stop one oversized chunk from truncating the whole index build`.
The patch-id is the durable anchor: `experiments` is rebased after every ship, so
the SHA above will eventually orphan.

Plan, in ascending cost. (1) and (2) are independent and both worth doing; (1)
is the cheap one that makes every future instance self-diagnosing.

1. **Lift the HTTP body into the error.** Wherever the dense-openai transport
   renders `dense openai status`, include the response body (or at minimum the
   `type` and `message` fields). A payload-size failure should say so.
2. **Segment and mean-pool in `cross_embed_memory`.** Split content into
   sub-ceiling segments, `embed_document` each, mean-pool into one vector. Pick
   the segment budget from the *model's* ceiling, not `ctx_size / parallel`.
3. **Startup probe.** Report effective per-slot context and the model's
   `n_ctx_train` at connect time, so a misconfiguration is visible before the
   first dropped write rather than after.
4. **Repair path.** Memories already written without vectors need re-embedding.
   Confirm whether the in-place re-embed migration picks up entries that *lack*
   a vector, or only those on the old naming convention — if the latter, the
   already-lost memories stay lost after the fix.
5. **Same treatment for oversized code chunks** in the sync path — the reporter
   flagged this as unverified, and it is (see Resume).

Not fixed yet. No SHA, no patch-id.

## Rediscovery on an old live server — 2026-11-04

During controlled-build/reload verification, writes of the complete `research/effort-steering/current` and `native-env-admission-20261104` memories persisted with status ok but returned `semantic anchor creation failed: embed status failed: http://127.0.0.1:48081/v1/embeddings — HTTP 500 ... input is too large to process. increase the physical batch size`. The smaller standalone `native-build-provenance-20261104` memory returned ok without that warning. The answering server was OLD PID1745637, dirty0eb6190ec, deleted executable, build_id439eb06e; the queued reload had not applied in this active turn. The topic files remain present; vector/anchor coverage was not measured and no loss count is claimed.

This is an observed large-input warning on an old runtime, related to this record and the tracked effective-ceiling residue9e6043f4db849185. It is not a verified recurrence on the current rebuilt product, nor proof that the old context-limit root cause equals this physical-batch failure. Do not silently treat memory status ok as semantic-anchor success. Follow up only on the actual updated live server if this symptom matters to the next workflow; no repeat onboarding, broad reindex or provider call was started.

## Tests added

None yet. Required before this can be called fixed:

- a unit test that `cross_embed_memory` on content above the segment budget
  produces one pooled vector rather than an error;
- a test that a transport error's payload-size cause survives into the warning
  string (guards fix 1 against regressing to `dense openai status`);
- a test pinning that a failed cross-embed does **not** report `status: "ok"`
  without a machine-readable `embedded: false` marker.


### 2026-08-26 — the coverage check (`899ced3b`, `6f6d2023`)

8 tests. `src/memory/mod.rs`:

- `coverage_separates_missing_orphan_and_present` — the load-bearing one.
  **Mutation-checked:** making the orphan diff a copy-paste of the missing diff
  (`stored.difference(&stored)`) fails only this test. The other four — including
  `coverage_clean_when_both_sides_agree` — passed with orphan detection entirely dead.
- `coverage_ignores_points_outside_the_topic_bucket` — regression for defect 1 above; a
  `preferences`/`unstructured` point is not an orphan.
- `coverage_ignores_other_projects_points` — a cross-project leak would report a broken
  index as complete, and the collection holds 1959 fixture points under `.tmp*` project
  ids (`docs/issues/2026-08-26-test-fixtures-write-into-the-live-memories-collection.md`).
- `coverage_matches_nested_topics`, `coverage_clean_when_both_sides_agree`,
  `coverage_caps_sample_but_not_count` (the count is the true total; only the sample caps).

`src/tools/semantic/index.rs`:

- `missing_hint_names_the_repair_and_rules_out_the_wrong_one` — pins that the hint says
  `migrate-memories --in-place` will NOT fix this, since that is what a reader would
  otherwise try and it reports success while changing nothing.
- `hint_clauses_are_separated_sentences` — regression for defect 2, pinning the seam
  (`!contains("lost 1 point")`) rather than adding a fourth substring that would have
  passed on the broken output.
- `clean_memory_hint_is_not_a_warning`.
## Workarounds

Keep individual structured memories under ~2000 tokens (~6-8KB) so the
single-request path stays inside `n_ctx_train`. Splitting one large memory into
several topics is retrieval-equivalent and embeds reliably. There is no way to
detect already-affected memories from the tool surface — query the memories DB
for rows lacking a vector.

## Resume

### Measured 2026-08-26 — which surface is actually reachable

Resume item 1 asked whether the code-indexing surface has the same hole. **It has
the same code shape but is NOT reachable on this stack**, and an earlier revision
of this section said the opposite ("the code-index surface is worse than the
memory surface"). That was read from the code and never measured. Corrected:

| Probe (live `POST /v1/embeddings`, CodeRankEmbed) | Result |
|---|---|
| per-input ceiling, binary search | **8000-8250 chars** (~2000-2062 tokens), matching `n_ctx_train` = 2048 |
| `256 × 1200` chars in one request (production `DEFAULT_FLUSH_BATCH`) | HTTP 200 — the limit is per **input**, not per batch total |
| `MAX(LENGTH(content))` by language | **1200 in every language**, markdown included; zero over 8000 — **read from a retired sqlite store**, see below |

`chunk_target` defaults to 1200 chars and the chunker enforces it as a hard cap,
so a chunk sits ~6.7× under the ceiling. The same holds on the reporter's
`--ctx-size 8192 --parallel 8` (1024 tokens/slot ≈ 4000 chars): still 3× clear.

> **⚠ Substrate correction, 2026-08-26 (`bug-fix-session-log:F-66`).** The third
> row above queried `.codescout/embeddings/codescout.db`, which on this host is a
> **retired** store — `CODESCOUT_VECTOR_BACKEND` is unset and
> `VectorBackend::resolve` defaults to Qdrant under `server-stack`, so the live
> index is Qdrant and that file had not been written all session. It is therefore
> evidence about a dead world.
>
> **The conclusion is unaffected**, because chunk size is a property of the code
> (`chunk_target` = 1200, enforced by the chunker) rather than of any store, and
> the same ceiling was measured independently in
> `docs/issues/archive/2026-08-11-chunk-size-for-model-dead-on-production-path.md`.
> Rows one and two are also unaffected — both were direct HTTP calls to the live
> embedder, as is every measurement the segmentation fix rests on.

So the two surfaces rank the other way round:

| Surface | Reachable? | Handling |
|---|---|---|
| **memory** (`memory/mod.rs:735`) | **Yes** — `cross_embed_memory` sends the whole memory in one request, no cap at any layer | error swallowed to a warning; write reports `ok`, vector missing |
| code index (`sync.rs:238` → `:403`) | **No, at `chunk_target` 1200** — needs a >8000-char single chunk | fixed in `a5f8e5ad`: isolate, skip, report |

The `a5f8e5ad` fix is therefore **defensive hardening of a real code defect, not a
repair of an observed failure on this configuration** — any batch failure from any
cause truncates the walk, and that is worth fixing regardless. But it does **not**
explain the reporter's truncated index, and this file no longer claims it does.
See the CORRECTION block in
`docs/issues/2026-08-26-index-status-claims-complete-without-checking-coverage.md`.

### The error strings, measured rather than quoted

This stack emits **HTTP 500** `input is too large to process. increase the
physical batch size` (`type: server_error`) — *not* the HTTP 400
`exceed_context_size_error` this issue documents. Two different llama.cpp paths
(n_batch vs n_ctx-per-slot) with different remedies. `67c548b9`'s first version of
`classify_search_error`'s size arm matched only the wording quoted in this issue,
so it would not have fired on the very stack it was written for — caught by
calling the real server, fixed, and both variants are now pinned by tests.

### Next concrete actions

1. **The memory surface is the live hole. Reproduce it**: `memory(action="write")`
   with >8250 chars of content, then `recall` a phrase unique to it. Expect
   `status: "ok"` with a `cross-embed failed` warning and no hit. Needs `cargo rb`
   + `/mcp` first, or the probe runs against the pre-fix binary.
2. **Segment and mean-pool in `cross_embed_memory`.** Budget from the *model's*
   ceiling — measured at ~2048 tokens here — not from `ctx_size / parallel`. Do
   not hardcode 2048: discover it, or make it configurable with that default.
3. Then the repair path (Fix step 4): confirm the in-place re-embed migration
   picks up memories that lack a vector, not just those on the old convention.
   Without it, memories already lost stay lost after the fix.

### Closed 2026-08-26 — nothing left that blocks archival

The subsections above are the record of the investigation; they are not open work. The
reported defect (silent loss of oversized embeds) is fixed and verified, and the
already-lost corpus is now detectable via `index(action="verify")`.

Two residues are declared in `unverified:` rather than left in prose, so a query reads
them:

- **Step 3, the startup probe** of the effective per-request ceiling. Never implemented.
  Worth its own file if it is to be worked — it is an earlier-detection improvement, not
  the reported defect.
- **Re-writing the 8 detected memories.** One `memory(action='write')` each, with current
  disk content. Detection was the hard half and it is done; the repair is mechanical.
## References

- GitHub issue #15 — <https://github.com/mareurs/codescout/issues/15>
- Reporter follow-up (the `n_ctx_train` correction) — comment 5354817007
- `src/tools/memory/mod.rs:340-371` (`cross_embed_memory`), `:735-737` (caller)
- `docs/issues/2026-08-26-onnx-local-path-lacks-coderankembed.md` — the
  suggested escape route from this bug, and why it is currently blocked
- `docs/issues/archive/2026-08-11-memory-documents-stored-query-prefixed.md` —
  prior art on the `embed_document` vs `embed` split in this same function

## Events

### note — 2026-11-05T19:39:09Z — unknown
<!-- event {"id":"01M6PKHSBGD93Z78VGYVZQTZ4G","kind":"note","created_at_ms":1793907549552,"author":null,"parent":"01M6KNHCHKHF8Q2VSNGRADWCER"} -->

> 2026-11-05, Codex root01a15ca9-f939-7603-acb5-01c6b02f68e2: memory(write, topic=research/effort-steering/current-history-through-external-admission-20261105) returned status ok plus an explicit semantic-anchor warning: HTTP500 from http://127.0.0.1:48081/v1/embeddings, input is too large to process; increase the physical batch size. Known oversized-embedding string, explicitly reported; this does not establish a return of the old silent-drop regression. Durable topic write succeeded; anchor creation did not. New concise current checkpoint and detailed live-pilot memory subsequently wrote status ok. No config change/retry; independent external offline MiniLM actor caches unaffected. Exact historical topic remains readable.
