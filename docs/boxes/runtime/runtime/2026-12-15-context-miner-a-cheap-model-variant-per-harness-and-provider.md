---
kind: entry
status: open
title: 'context-miner: a cheap-model variant per harness and provider (Claude Code now; Codex, Gemini, others)'
created: 2026-12-15
entry_kind: residual
log:
- '2026-12-15 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-15
topics:
- context-miner
---

**Operator ask (2026-12-14, during Task 1 review):** the context-miner must also run on the other harnesses. For each harness we need the model tier per provider, e.g. Sonnet (Anthropic), Luna, hydrogen (Gemini). The operator's words; the names Luna and hydrogen are not yet mapped to a provider or model id.

**Today:** v1 is Claude Code only. `agents/context-miner.md` pins `model: haiku`; the guide and the lessons arrive through the SubagentStart hook, which exists only in Claude Code.

**To decide after Task 6 (not in the v1 plan):**
- Which harnesses: Codex, Gemini CLI / agy, OpenCode (session-bridge names them).
- For each: the agent-definition format, the model id of the cheap tier, and how guide + lessons reach the miner when the harness has no SubagentStart hook (the `codescout guide context-miner` CLI from Task 2 is the neutral source).
- Whether the eval (Task 6 Step 4) runs once per model tier.
- The operator answered on 2026-12-14: Luna is OpenAI and Hydrogen is Gemini; the work is parked until the operator takes it up. The model ids are not mapped yet.
- Freehand (external consumer harness/architecture) found that presets help weaker models: a cheap tier may need more structure than a frontier one, so measure each tier.

**Promoted from:** scratch box of session a5e0a5d8-272a-495c-b0fb-f7cdc17533f8, entry 2026-12-13-context-miner-a-cheap-model-variant-per-harness-and-provider
