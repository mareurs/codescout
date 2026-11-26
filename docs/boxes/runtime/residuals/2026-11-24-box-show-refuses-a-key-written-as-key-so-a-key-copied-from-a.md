---
kind: entry
status: done
title: box show refuses a key written as [[key]], so a key copied from a citation or a hot-view line fails with no entry matches
closed: 2026-11-26
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 open -> done codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-11-26
---

**What is open.** `codescout box laws show '[[kotlin-lsp-circuit-breaker]]'` is refused, although the hot view and the docs print keys in that form. The anchored-entries block prints the bare key to avoid it. This costs an agent one failed call whenever it copies the wikilink form.

**Where it came from.** Final review of S2 (Minor 5). The lenient-verb rule (IRON LAW 6, ADR `a-box-verb-does-what-the-agent-meant`) says a verb does what the agent meant.

**What would close it.** Strip a surrounding `[[ ]]` from the entry argument of every core box verb (`show`, `edit`, `close`, `reaffirm`, `supersede`, `promote`), say in one line that it was stripped, and add a test per verb that takes a key.

## Closed

Fixed in 02db09818. `read::resolve` drops a surrounding `[[ ]]` (spaces inside or around allowed) before it matches, and every verb of the entry's list reaches it: `show` (read.rs), `edit` and `close` (rewrite.rs), `reaffirm` and `supersede` (write.rs), `promote` (promote.rs). A unit test (RED first) pins the seam, including a fragment inside the brackets, an unbalanced `[[key` that stays refused, and a refusal that names the stripped word. One CLI test runs `show` and `reaffirm` with `[[key]]` through the binary.

Ruling: no extra line says the brackets were stripped. The answer of each verb already names the entry it found, which says what was understood, and an extra line costs tokens on every call. The installed binary takes the form after `./scripts/rb.sh` and `/mcp`.
