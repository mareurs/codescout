---
kind: entry
status: done
title: 'The live check found tool_use_id NULL on every row: rmcp puts _meta in RequestContext.meta, and the test built params in-process'
closed: 2026-09-26
created: 2026-09-26
entry_kind: friction
status_since: 2026-09-26
archived: 2026-12-01
---

## F-17 — The live check found tool_use_id NULL on every row: rmcp puts _meta in RequestContext.meta, and the test built params in-process

**Valid:** dated 2026-09-26

**Observed:** Part A shipped `tool_use_id` (read from `_meta["claudecode/toolUseId"]` inside `call_tool_inner`), with a test through `call_tool_inner` named after "the production funnel". The plan's live exact-join check (Task 3 Step 2) found `tool_use_id` NULL on 49 of 49 live rows of session `3c5b02df`, window 11:22:16–11:40 UTC, against a server started 11:22:16 UTC on the rebuilt binary. `deliveries_json` was populated on the same rows, which proves the binary was new.

**Expected:** Non-NULL, and matching the transcript's `tool_use` ids exactly once each.

**Gap:** rmcp 1.3.0 deserializes a `tools/call` through a `WithMeta<P>` proxy: a named `_meta` field beside `#[serde(flatten)] _rest: P`. serde gives a flattened field only the keys the named fields left, so `CallToolRequestParams.meta` is always `None` on the wire. The Meta goes to `Request.extensions`, then to `RequestContext.meta`. Reproduced in a scratch crate against rmcp's real deserializer: `params.meta = None`; the extensions Meta holds both `claudecode/toolUseId` and `progressToken`. The existing test deserialized `CallToolRequestParams` DIRECTLY, and the struct's own serde does read `_meta`. So the test exercised serde and still missed the one entry point the wire uses. The pre-existing `conversation_from_meta` tier is dead in production the same way.

**Cost:** Every row since Part A shipped needs the heuristic join, and the conversation tier could never have fired once a client sent its key. No test, gate or review caught it: Task 1's Opus-tier review approved the shape. Only the plan's live check, which the plan owned as a separate step, could reach it.

**Lesson:** "Through the production funnel" means through the TRANSPORT, not the first function the harness can call. When a value arrives from the wire, the test's input must be bytes through the real deserializer. A struct built in-process, even by `serde_json::from_value`, is the exact shape the failure hides in. A plan step that runs the real binary against the real client is the instrument here, not a formality after the tests.

**Fix:** bug `922981c9afdd2a42` (archived), 6f6349ca (patch-id `6bff20b066abbae151bbfd9762d1a4dad6b2b65b`): fold `req_ctx.meta` into `req.meta` in `call_tool`, with an end-to-end duplex-transport test whose deletion mutant is killed on the assertion. **Verified live 2026-09-27:** session `0cbae2f0`, the first to reconnect to the rebuilt binary, recorded 85 non-NULL `tool_use_id`s (04:58:01–05:55:38 UTC), each occurring exactly once across its 7 transcript files. Status `fixed-verified`.

**Index row:** | F-17 | 2026-09-26 | high | architectural | fixed-verified | The live check found `tool_use_id` NULL on every row: rmcp puts `_meta` in RequestContext.meta, and the test built params in-process |
