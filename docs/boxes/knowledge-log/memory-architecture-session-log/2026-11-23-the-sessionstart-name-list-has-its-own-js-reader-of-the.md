---
kind: entry
status: open
title: The SessionStart name list has its own JS reader of the memory layout, so a described index cannot be added in Rust alone
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
---

## F-2 — The SessionStart name list has its own JS reader of the memory layout, so a described index cannot be added in Rust alone

**Valid:** dated 2026-11-23

**Observed:** The option C synthesis proposed to push the list of memory names once, with one description line per topic, and to drop the other two copies. The list in the SessionStart hook does not come from the server. `hooks/detect.mjs` (about lines 172-212, in `../claude-plugins/codescout-companion`) walks `.codescout/memories/` in JavaScript and builds `CS_MEMORY_NAMES` itself. Its comment says that it copies the rules of `MemoryStore::list` (walkdir, path keys, `/` separators). The same list feeds the subagent block (`hooks/subagent-guidance.mjs`), which replaces the `memory(action="list")` call.

**Plan said:** add the description line in the server, and the index improves everywhere.

**Reality:** there are two readers of one layout, one in Rust and one in JavaScript. A description line added only in Rust leaves the hook and every subagent on bare names. A description parser added in JavaScript makes a second parser of the topic format, which is the drift that the 2026-11-15 design note rejected for the hot view (`/home/marius/work/claude/plugins/notes/2026-11-15-memory-system-for-ledgers-design-note.md`, § Consequences found after the decisions, decision 4).

**Consequence for the design:** the described index needs one renderer in the binary (a CLI command, like `codescout hot-view`), and the hook calls it. This is the same shape as the hot view (`hooks/hot-view.mjs:56` spawns `codescout hot-view <key> --project <root>`).

**Second finding, same scout:** `extract_title` (`src/tools/memory/mod.rs:105-119`) takes the first sentence up to 80 characters. It serves the legacy `remember` records, not topic files. A topic description has no existing source, so the design must choose one (the `# title` line, or a declared first line).

**Index row:** | F-2 | 2026-11-23 | med | architectural | open | **The SessionStart name list has its own JS reader of the memory layout** |
