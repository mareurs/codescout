---
kind: entry
status: current
title: A model reads a tool-use guide, after a tool call that a guide serves
anchors:
- src/prompts/guides/progressive-disclosure.md sha256:db79ac409543a946d24e697c5852ae2a42e268accd6f647439ffded93a22c47c
- src/prompts/guides/workspace-state.md sha256:3972cc4230ed49d39304a38d0e6b0af6034948a5eb7e141d5ddba10d4c952f52
- src/prompts/guides/symbol-navigation.md sha256:4f77382652372d63382f3f8c2b84e9caae7df6b0833e0226af7f7bcbfc77b499
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: a model after a tool call
ships: all
status_since: 2026-12-13
---

**When:** on the first call of the session that names the topic ([[2026-12-13-a-model-reads-a-guide-and-its-hint-after-the-first-tool-call]]). `progressive-disclosure` is named by `grep` (`src/tools/grep.rs`), `read_file` (`src/tools/read_file.rs`), `tree` (`src/tools/tree.rs`), `run_command` (`src/tools/run_command/mod.rs`), `search_by_description` (`src/tools/semantic/semantic_search.rs`), and by `symbols`, `references` or `call_graph` when the result overflows (`src/tools/symbol/symbols.rs`, `src/tools/symbol/references.rs`, `src/tools/symbol/call_graph/mod.rs`). `symbol-navigation` follows those three when the result fits. `progressive-disclosure` ships only when the response overflowed: `emit_guide_sections` skips it unless `ctx.overflowing` (`src/engines/emitters.rs`; set from `exceeds_inline_limit`, `src/tools/core/types.rs`). `workspace-state` follows `workspace` (`src/tools/config/mod.rs`) and is delivered again after a compaction (`workspace(action="status", post_compact=true)` clears the ledger; `server::guide_hint_tests::post_compact_rearms_guide_hints`, `src/server.rs`, asserts it and drives `doc` through the test registry) and for a subagent at dispatch (`src/tools/guide_rearm.rs`, a request file that the companion's `SubagentStart` hook writes).
**Fed by:** nothing at run time: static files. `progressive-disclosure` and `librarian` declare `serves:` sections, so only the section for the call ships.
**Holds / Must not hold:** `progressive-disclosure` holds how a buffered result is read (`@cmd_*`, `@tool_*`, `json_path`). `workspace-state` holds home and foreign activation and the per-call `workspace=` pin. `symbol-navigation` holds the name-path form and the kind per language. Must not exceed 16 KiB, the auto-inject bound (on 2026-12-13 `workspace-state.md` is 3,585 B and `iron-laws-detail.md` 14,766 B; the comment at `guide_emit.rs` still says 18,127 B and 12,164 B); must not restate the pipe-capture internals (`capture_incomplete`, `filter_not_run`, `unfiltered_truncated`) in `progressive-disclosure`: guarded by `progressive_disclosure_guide_teaches_the_pipe_fallback_without_internal_capture_details` (`src/prompts/mod.rs`).

## Reaffirmed

2026-12-13: re-hashed: @seg markers added, text unchanged
