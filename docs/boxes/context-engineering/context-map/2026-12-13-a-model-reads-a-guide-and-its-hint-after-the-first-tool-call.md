---
kind: entry
status: current
title: A model reads a guide and its hint, after the first tool call that a guide serves
anchors:
- src/tools/core/guide_emit.rs#inject_hint sha256:b78787868766a5ce7e72c01d560885417fedf152d96e62dff17336c5ef8da868
- src/tools/core/guide_emit.rs#guide_blocks_for sha256:a0f9893c238717900894f66c9b28724221259acfb4ed70c859e169c593159593
- src/tools/core/guide_emit.rs#MAX_AUTO_INJECT_GUIDE_BYTES sha256:0c2c23fb8e975e1681c134480b767b775db7b21fe6a95f01bb97c439cd4173e5
- src/prompts/mod.rs#topic_body sha256:3366d690b2b8ca204ae8be5a457118f17217b28d995b02f59320ed420245aa4e
- src/prompts/mod.rs#GUIDE_TOPICS sha256:41d726b55178bfdc1aea058197b56ac8c90c94f3bdc2c10224a29b6cd43d19e8
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-13 current confirmed codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
- '2026-12-14 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
reader: a model after a tool call
status_since: 2026-12-14
---

**When:** on a tool call whose result or call shape a guide serves, once for each topic in a session, which the session ledger tracks. `emit_guide_sections` (`src/engines/emitters.rs:111` at `HEAD`) names the topic: the tool's own `relevant_guide_topic` reads the result and goes first (for example `src/tools/grep.rs:159`, `src/tools/read_file.rs:30`, `src/tools/config/mod.rs:173`), then the section a guide declares for this call shape. The session ledger (`src/tools/guide_ledger.rs`) stamps the topic, so the guide does not come twice. `progressive-disclosure` ships only when the response overflowed (`ctx.overflowing`). A `doc` call has no MCP path: its guide comes through the door ([[2026-12-13-a-caller-of-codescout-call-reads-a-guide-and-a-teach-line-in]]).
**Fed by:** `GUIDE_TOPICS` and `topic_body` (`src/prompts/mod.rs:552`, `:779`) register the bodies, each read through `assembled!`: `build.rs` puts the box text files in place of the `@box` segments and removes the `@seg` marker lines, so the text a model reads holds neither marker; a topic that declares `serves:` sections ships only the matched section (`guide_blocks_for`, `src/tools/core/guide_emit.rs:236`). `inject_hint` (`:87`) writes the `_guide_hint` field of the JSON result, one sentence that says whether the whole guide, a section, a preamble, a size notice, the short subagent form or a reminder follows.
**Holds / Must not hold:** holds the body of one guide or one section and a one-line hint. Must not ship a guide over `MAX_AUTO_INJECT_GUIDE_BYTES` (16 KiB, `guide_emit.rs:59`): the harness may save an oversized result to disk and show the model only a preview, so a larger guide ships a size notice and stays unstamped. Must not promise content that does not arrive: `_guide_hint` is set only when a block ships.

## Reaffirmed

2026-12-13: Reread after 9b8f267fa: topic_body wraps each guide in stripped!, so a guide body is the bytes it was before the @seg markers, minus the marker lines the commit removes again; SUBAGENT_OPENING_BODY and REMINDER_OPENING_BODY are LazyLock<String> over the same files, read by subagent_opener_block and reminder_opener_block as_str(). When, Fed by and Holds/Must not hold still describe the code; line numbers refreshed.

2026-12-13: Reread after the context-miner guide: GUIDE_TOPICS and topic_body gained one pull-only topic; the registry, the stripped! wrapping and the delivery rules are unchanged. Line of topic_body refreshed to :792.

2026-12-14: Reread after merging experiments into prompt-text-in-the-box: topic_body gained the context-miner arm, read through assembled! like the others; context-miner joined PROMPT_SOURCES (no @box in it, so its text is unchanged). When, Fed by and Holds/Must not hold still describe the code; line of topic_body refreshed to :779.
