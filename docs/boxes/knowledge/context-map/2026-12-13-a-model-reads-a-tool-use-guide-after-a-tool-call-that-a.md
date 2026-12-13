---
kind: entry
status: current
title: A model reads a tool-use guide, after a tool call that a guide serves
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
reader: a model after a tool call
status_since: 2026-12-13
anchors:
- src/prompts/guides/progressive-disclosure.md sha256:5c51253a16cd7654f32c47d485d5e08a37e8eef01ea92dba72bf3d8f9db7d2fc
- src/prompts/guides/workspace-state.md sha256:c781a62a1dab48b46d7d56160fc298439ba03afe70462c85c21185be2b4b45a3
- src/prompts/guides/symbol-navigation.md sha256:07fb74e206ce91caf7a9fd35ed39f5c4a621d23a8a562a6025d6f8f15b469c13
---

**When:** on the first call of the session that names the topic ([[2026-12-13-a-model-reads-a-guide-and-its-hint-after-the-first-tool-call]]). `progressive-disclosure` is named by `grep` (`src/tools/grep.rs:153`), `read_file` (`src/tools/read_file.rs:30`), `tree` (`src/tools/tree.rs:34`), `run_command` (`src/tools/run_command/mod.rs:313`), `search_by_description` (`src/tools/semantic/semantic_search.rs:663`), and by `symbols`, `references` or `call_graph` when the result overflows (`src/tools/symbol/symbols.rs:128-132`, `src/tools/symbol/references.rs:893-897`, `src/tools/symbol/call_graph/mod.rs:710-714`). `symbol-navigation` follows those three when the result fits. `progressive-disclosure` ships only when the response overflowed: `emit_guide_sections` skips it unless `ctx.overflowing` (`src/engines/emitters.rs:111` at `HEAD`; set from `exceeds_inline_limit`, `src/tools/core/types.rs:1953`). `workspace-state` follows `workspace` (`src/tools/config/mod.rs:194`) and is delivered again after a compaction (`workspace(action="status", post_compact=true)` clears the ledger; `server::guide_hint_tests::post_compact_rearms_guide_hints`, `src/server.rs:17591`, asserts it and drives `doc` through the test registry) and for a subagent at dispatch (`src/tools/guide_rearm.rs`, a request file that the companion's `SubagentStart` hook writes).
**Fed by:** nothing at run time: static files. `progressive-disclosure` and `librarian` declare `serves:` sections, so only the section for the call ships.
**Holds / Must not hold:** `progressive-disclosure` holds how a buffered result is read (`@cmd_*`, `@tool_*`, `json_path`). `workspace-state` holds home and foreign activation and the per-call `workspace=` pin. `symbol-navigation` holds the name-path form and the kind per language. Must not exceed 16 KiB, the auto-inject bound (on 2026-12-13 `workspace-state.md` is 3,585 B and `iron-laws-detail.md` 14,766 B; the comment at `guide_emit.rs:53-57` still says 18,127 B and 12,164 B); must not restate the pipe-capture internals (`capture_incomplete`, `filter_not_run`, `unfiltered_truncated`) in `progressive-disclosure`: guarded by `progressive_disclosure_guide_teaches_the_pipe_fallback_without_internal_capture_details` (`src/prompts/mod.rs:2909`).
