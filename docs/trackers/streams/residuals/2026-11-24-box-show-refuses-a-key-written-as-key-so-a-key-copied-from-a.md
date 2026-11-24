---
kind: entry
status: open
title: box show refuses a key written as [[key]], so a key copied from a citation or a hot-view line fails with no entry matches
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-11-24
---

**What is open.** `codescout box laws show '[[kotlin-lsp-circuit-breaker]]'` is refused, although the hot view and the docs print keys in that form. The anchored-entries block prints the bare key to avoid it. This costs an agent one failed call whenever it copies the wikilink form.

**Where it came from.** Final review of S2 (Minor 5). The lenient-verb rule (IRON LAW 6, ADR `a-box-verb-does-what-the-agent-meant`) says a verb does what the agent meant.

**What would close it.** Strip a surrounding `[[ ]]` from the entry argument of every core box verb (`show`, `edit`, `close`, `reaffirm`, `supersede`, `promote`), say in one line that it was stripped, and add a test per verb that takes a key.
