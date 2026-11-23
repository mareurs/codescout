---
id: b16df8e5e53a7a60
kind: tracker
status: draft
title: Memory Architecture — Session Log
tags:
- architecture
- memory
- session-log
topic: memory-architecture
entry_prefix:
- F
- W
snapshot_anchor: '| ID | Date | Severity | Category | Status | Title |'
entry_high_water_F: 2
---

# Memory Architecture — Session Log

## Purpose

Frictions (F-N) and wins (W-N) of the work stream that designs where memories live (per box, repo-wide, user-wide), how they are retrieved, and how they reach the prompt. Status vocabulary follows `docs/templates/session-log.md`. This is a prose ledger; the librarian allocates the ids.

## Index

| ID | Date | Severity | Category | Status | Title |
|----|------|---------:|----------|--------|-------|
| F-1 | 2026-11-23 | med | plan-drift | open | **Option C asked for a fifth status class; deferred + revisit_by already does it** |
| F-2 | 2026-11-23 | med | architectural | open | **The SessionStart name list has its own JS reader of the memory layout** |

## Wins Index

| ID | Date | Impact | Pattern | Counterfactual | Status |
|----|------|-------:|---------|----------------|--------|

## F-1 — Option C asked for a fifth status class; the hot view already keeps a deferred entry out until its revisit_by is due

**Valid:** dated 2026-11-23

**Observed:** The option C synthesis of this session said that reference knowledge in a box (research findings, the procedures of the `debug` box) needs a new status class that is neither hot nor terminal. The code already has one. `StatusClass` has exactly four classes (`src/librarian/lifecycle/schema.rs:17-22`). `hot_view` (`src/librarian/lifecycle/hot_view.rs:120-215`) lists a `Blocked` or `Deferred` entry only when its `revisit_by` is due or when it is a suspect decision. A deferred entry that is not due stays out of the hot view and is not terminal.

**Plan said:** add a status class `reference` to `StatusClass` and teach `hot_view` to skip it.

**Reality:** declare a status word of class `deferred` (for example `reference: deferred`) and give each entry a `revisit_by` date. The entry is not hot until that date, and on that date it comes back as revisit-due. So the review date is also the staleness review of the knowledge, with no new code.

**Evidence:** The `debug` box readme (`docs/trackers/ledgers/debug/readme.md`) declares `current: open`, `stale: open` and `stale_after: 60d`, so its reference recipes are hot by design (15 hot in the `codescout box` view of 2026-11-23).

**Cost avoided:** a fifth `StatusClass` variant touches every `match` on `StatusClass` and the schema parser. The deferred form needs only readme changes.

**Limit:** a `deferred` entry with no `revisit_by` counts as `unclassified` in `hot_view` (same function), so every reference entry must carry the date. `StatusClass::needs_revisit` already requires it for `Blocked` and `Deferred`.

## F-2 — The SessionStart name list has its own JS reader of the memory layout, so a described index cannot be added in Rust alone

**Valid:** dated 2026-11-23

**Observed:** The option C synthesis proposed to push the list of memory names once, with one description line per topic, and to drop the other two copies. The list in the SessionStart hook does not come from the server. `hooks/detect.mjs` (about lines 172-212, in `../claude-plugins/codescout-companion`) walks `.codescout/memories/` in JavaScript and builds `CS_MEMORY_NAMES` itself. Its comment says that it copies the rules of `MemoryStore::list` (walkdir, path keys, `/` separators). The same list feeds the subagent block (`hooks/subagent-guidance.mjs`), which replaces the `memory(action="list")` call.

**Plan said:** add the description line in the server, and the index improves everywhere.

**Reality:** there are two readers of one layout, one in Rust and one in JavaScript. A description line added only in Rust leaves the hook and every subagent on bare names. A description parser added in JavaScript makes a second parser of the topic format, which is the drift that the 2026-11-15 design note rejected for the hot view (`/home/marius/work/claude/plugins/notes/2026-11-15-memory-system-for-ledgers-design-note.md`, § Consequences found after the decisions, decision 4).

**Consequence for the design:** the described index needs one renderer in the binary (a CLI command, like `codescout hot-view`), and the hook calls it. This is the same shape as the hot view (`hooks/hot-view.mjs:56` spawns `codescout hot-view <key> --project <root>`).

**Second finding, same scout:** `extract_title` (`src/tools/memory/mod.rs:105-119`) takes the first sentence up to 80 characters. It serves the legacy `remember` records, not topic files. A topic description has no existing source, so the design must choose one (the `# title` line, or a declared first line).

## Template for new entries

<!-- New F-N / W-N entries land above this line. -->
