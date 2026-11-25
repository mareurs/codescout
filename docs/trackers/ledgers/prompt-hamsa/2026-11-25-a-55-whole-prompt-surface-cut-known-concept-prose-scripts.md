---
kind: entry
status: open
title: 'A-55: Whole prompt surface: cut known-concept prose, scripts, history and copies in stages'
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-55
**Date:** 2026-11-24
**Artifact:** whole prompt surface: tools/list, .codescout/system-prompt.md, companion hooks, src/prompts/guides/, onboarding slices + templates
**Gap:** A stranger cannot tell contract from teaching: known concepts explained in full (RFC 7396, JSONPath, MongoDB-style filters), step scripts and rationalization tables, internals and history, triple copies. Onboarding could not reach its own Phase 3 (fused headings).
**Move:** Staged cut. Stage 1 (shipped 1cc851c54, 41f092a7e, 781ac0d64; claude-plugins 2ffe48f, 172cc99): stale text, history, Rust internals, the fused headings. Stage 2: name known patterns and state only the deviation; goal + done-condition over scripts; A-arm (inspection + usage.db before/after) for copies/internals, B-arm (prompt-tdd deletion check) for the onboarding rewrite and the Iron Law 3 pipe section.
**Prediction:** Per-tool RecoverableError rate, param_aliases correction rate and same-tool retry rate stay within noise of the 2026-11-24 14-day baseline (e.g. edit_file 8.68% err, read_file 4.22%, edit_code 6.12%, doc 4.29%) after the tools/list cuts; a cut that removed a contract shows as a rise on that one tool (watch doc.patch arrays, edit_code.at_line).
**Confidence:** medium: usage.db sees MCP calls only, keeps 30 days, and a week's rates mix in what tasks ran

## A-55 — Whole prompt surface: cut known-concept prose, scripts, history and copies in stages

**Valid:** dated 2026-11-24

**Symptom:** operator wants the surface cut hard and the model left freer; no failing output, so every cut is a deletion carrying the H12 burden.

**Baseline (usage.db, 14 days to bf44412a9, MCP calls ≥20):** run_command 48,638 calls 1.92% err; read_file 27,824 4.22%; grep 21,565 0.44%; edit_file 12,333 8.68%; symbols 11,569 0.54%; edit_code 4,607 6.12%; doc 4,006 4.29%; create_file 2,813 3.70%; memory 554 5.60%. Query: `SELECT tool_name, COUNT(*), 100.0*SUM(outcome!='success')/COUNT(*), 100.0*SUM(output_json LIKE '%param_aliases%')/COUNT(*) FROM tool_calls WHERE called_at >= datetime('now','-14 days') AND tool_name NOT LIKE 'call:%' GROUP BY 1`.

**Stage 1 savings (bytes):** onboarding slice −1,239; stored system-prompt draft −170; dispatch text ≈ −1.1 KB; progressive-disclosure guide −945; tools/list ≈ −490 chars (<1% of ~54K). Value was correctness, not size.

**Eval status:** absent for stage 1 (N=0, unverified); stage 2 pairs the A/B arms above.
