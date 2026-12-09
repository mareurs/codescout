---
kind: entry
status: held
title: 'A-13: Fable foot-gun sweep: reasoning-extraction + token-countdown — ALL surfaces CLEAN'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 held created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-13
**Date:** 2026-07-07
**Artifact:** ALL delivered prompt surfaces: 3 source.md slices, 9 get_guide bodies, builders.rs, onboarding/memory templates, generated system-prompt.md, session-start memories, CLAUDE.md, companion-plugin hook text, Rust-side hint strings
**Gap:** Fable migration foot-guns (fable-tuning [[codex-pilot-checks-2026-10-13:T-7]]): reasoning-extraction (instructing the model to echo raw CoT into output) + token-countdown surfacing (telling the model about its remaining context/output budget)
**Move:** two-pattern-family grep sweep (reasoning-echo phrasings; countdown/budget phrasings) across every delivered surface incl. companion repo + all src/**.rs strings; every hit reviewed in context
**Prediction:** n/a — audit of existing text, no intervention
**Confidence:** high (phrasing-variant coverage; all hits classified)
**Outcome:** **CLEAN — zero foot-gun instances on either axis.** All hits benign: research memories describing eval methodology, a retry-budget counter in workspace onboarding, doc/test comments never delivered. Only token language the model sees is tool-OUTPUT sizing (progressive-disclosure buffering thresholds) — references result buffering, not the model's own remaining context; not the foot-gun. [[codex-pilot-checks-2026-10-13:T-7]] closed same day.

## A-13 — Fable foot-gun sweep: reasoning-extraction + token-countdown — ALL surfaces CLEAN

**Symptom:** none observed — pre-emptive audit, run as fable-tuning **[[fable-tuning-tasks:FT-7]]**. Anthropic's Fable migration guidance names two prompt foot-guns: instructing the model to echo raw reasoning into output (degrades extended-thinking models), and surfacing the model's remaining token/context budget (triggers premature wrap-up).

**Prompt under audit:** every delivered surface — `source.md` slices (server_instructions, onboarding), all 9 `get_guide` bodies, `builders.rs` draft, onboarding/memory templates, generated `.codescout/system-prompt.md`, session-start memories, `CLAUDE.md`, codescout-companion hook/skill text, and all model-facing Rust hint strings (`src/**/*.rs`).

**Method:** two grep pattern families (reasoning-echo phrasings: chain-of-thought / think step / show-your-reasoning / verbalize / thought process; countdown phrasings: tokens left/remaining, remaining budget, running low/out, wrap up, countdown, % of context), case-insensitive, every hit read in context.

**Outcome (2026-07-07): CLEAN — zero instances on either axis.** Hits classified: research memories *describing* eval methodology (`loadbearing-mcp-guidance`, `sakana-fugu-integration`), the fable-tuning memory naming this very task, a "retry budget" counter in `workspace_onboarding_prompt.md` (not a token countdown), and doc/test comments never delivered to the model. Boundary case worth pinning: the progressive-disclosure guide's token numbers (`MAX_INLINE_TOKENS` 2,500, byte thresholds) describe **tool-output buffering**, not the model's own remaining context — that is sizing guidance for results, not a countdown, and does not match the foot-gun mechanism. Nothing to ship; the value is the recorded negative (don't re-audit without a new surface).

**Cross-refs:** fable-tuning [[fable-tuning-tasks:FT-7]] (closed by this entry), FND-8/FND-9 (migration-guide findings motivating it), [[2026-11-25-a-2-codescout-claude-md-dead-tool-names-a-cross-surface:A-2]] (the surface inventory this sweep reused).
