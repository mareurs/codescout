---
kind: entry
status: open
title: 'A-15: same-repo subagents never learn project memories exist: `memory` / `semantic_search` / `get_guide` 0 of 10'
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-15
**Date:** 2026-07-10
**Artifact:** PROPOSED exploration-bootstrap block for codescout-companion subagent-guidance.sh (SubagentStart injection): memory-discoverability pointer + search-tool decision quickref
**Gap:** Same-repo code-exploring subagents receive CODESCOUT RULES + CLAUDE.md but never learn project memories exist (memory-list banner is SessionStart-only, main agent only) and never see server_instructions' search quickref (claude-code#29655). Field data session fc0e9019, n=10 subagents: memory() 0/10, semantic_search 0/10, get_guide 0/10; denied native-Read attempts in 6/10. The reported 'grep-heavy, symbols-light' symptom NOT confirmed — 8/10 were symbols-first (21-40 symbols vs 8-18 grep); the two grep-heavy agents ran grep-shaped tasks. Exploration-QUALITY deficit unproven (audits still found real bugs).
**Move:** Draft v1 block (2 lines: memory bootstrap + search-tool decision); n=1 treatment smoke via prompt-prepend proxy (channel inert per A-9/A-10), then pre-registered prompt-tdd eval N>=10, pinned model, before shipping to the hook
**Prediction:** With the block injected, a code-exploration subagent (a) calls memory(action=list/read) within its first 3 tool calls and reads >=1 task-relevant topic, and (b) routes its first concept-shaped lookup through semantic_search or symbols, not grep. Base arm: 0/10 memory reads.
**Confidence:** medium (mechanism-level prediction; the quality delta that should decide ship/no-ship is unmeasured — 6 of 9 prior intervention audits landed no-ship on exactly this kind of gap)

## A-15 — same-repo subagents never learn project memories exist: `memory` / `semantic_search` / `get_guide` 0 of 10

**Valid:** dated 2026-07-10

**Gap, measured — and the reported symptom was refuted.** Same-repo code-exploring subagents get
CODESCOUT RULES + CLAUDE.md but never learn memories exist (the memory-list banner is
SessionStart-only, main agent only) and never see `server_instructions`' search quickref
(claude-code#29655). Field data, session `fc0e9019`, n=10: `memory()` 0/10, `semantic_search` 0/10,
`get_guide` 0/10, denied native-`Read` attempts in 6/10. But *"grep-heavy, symbols-light"* did
**not** hold — 8 of 10 were symbols-first (21-40 symbols against 8-18 greps), and the two grep-heavy
agents had grep-shaped tasks. Exploration-*quality* deficit unproven: the audits still found real
bugs. Full row in params.
