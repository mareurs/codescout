---
kind: entry
status: live
title: 'Source study of 11 harnesses: none retrieves code with embeddings; tool counts range 1 to 109'
created: 2026-12-05
entry_kind: harness
evidence: primary
harnesses:
- Claude Code
- Codex CLI
- Gemini CLI
- Mistral Vibe
- OpenHands
- Aider
- Mini-SWE-Agent
- Hermes
- Pi
- OpenCode
- OpenClaw
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://arxiv.org/html/2609.00006v1
status_since: 2026-12-05
---

**Valid:** dated 2026-07-15

**Claim:** Barbaste, Darrigol, Vu, Wiltberger (Wavestone AI Lab), "Harness Engineering: Anatomy, Architecture, and Evolution of Coding Agents", arXiv 2609.00006v1, versions pinned July 2026. A source-code study, not a benchmark: it does not rank.

**Numbers:**
- Tools: Mini-SWE-Agent 1 (bash only), Pi 7, Claude Code 43 (typed, deferred loading), Hermes 69, OpenClaw 109+.
- Extensibility: SKILL.md skills in 9 of 11, MCP in 8 of 11.
- Context: threshold-triggered compaction in 7 systems; Aider summarises recursively; OpenHands has pluggable condensation; Codex keeps cross-session memory; Gemini CLI distils a context graph.
- Search: "none retrieves code with vector embeddings"; all use deterministic retrieval (ripgrep, tree-sitter, glob, Markdown context files). Aider has the only ranked repo map.
- Subagents: prescriptive in Claude Code and Codex, config-gated in Hermes, child sessions in OpenCode, an extension in Pi, none in Aider.
- Self-reported SWE-bench Verified, spring 2026 (left out of the paper's main table): OpenHands 77.6 %, Mini-SWE-Agent 74 %+, Claude Code 72.7 %, Codex 69.1 %.
- The authors observe that loop sophistication does not predict benchmark score.

**Caveats:** Only the first 100,000 of 295,275 characters were read; the visible part says nothing on LSP use in the 11 systems. Read on 2026-12-05 through WebFetch, which summarises the page with a small model; the numbers are single-source and were not re-measured by us.

**For codescout:** Semantic code search and LSP navigation are absent from all 11 harnesses in the visible text. codescout adds both through MCP, so a harness gets them only as an extra tool surface. Whether that pays is the open measurement.
