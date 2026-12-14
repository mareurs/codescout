---
kind: entry
status: dropped
title: 'Setup A/B fresh live tasks: not onboarded, codescout arms would lose the LSP tools (measured 2026-11-09)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Moved from the topic `research/setup-ab-fresh-onboarding-20261109` on 2026-12-14.**

Trigger: another project found that in a temp directory codescout reports `languages: []`, which hides the tools that need LSP (`references`, `call_graph`, `symbol_at`); after activating a repo with detected languages they appear. Same mechanism as arms.py round-4 ruling I1 (`LSP_GATED_TOOLS`; only `onboarding` writes the detected languages; `codescout index` does not).

Measured with the study's own mcp_probe in a throwaway container (--network none, removed after) from `sab-arm-nushell__nushell-19283:f9b0fc9f8-v2`, server started as the arm starts it (`/opt/sab/bin/codescout start --debug`, cwd /testbed):
- before onboarding: 18 tools, `call_graph`/`references`/`symbol_at` missing; /testbed/.codescout does not exist in the fresh arm images (also RA-22992).
- after onboarding (3 s, no error): 21 tools, the three present; detected languages bash, javascript, markdown, python, rust. onboarding wrote `[embeddings] model = local:JinaEmbeddingsV2BaseCode` (hardware recommendation), which `arms.prepare_index` replaces with the daily CodeRankEmbed.
Probe outputs: job tmp onboard-probe/ (not git).

Consequence: the fresh live tasks (`kind: live`, bare only, no Qdrant template) have had NO onboarding or index. The pool v2 screens are bare-arm, so they are unaffected. Running the cs/full arms on them needs `arms.prepare_index` per task image first (onboarding, set daily embeddings, memories cleanup, `codescout index`, commit config only, index state untracked), then re-verify 21 tools in the committed image, then a new bundle/registration. Do one task first (RA-22992) and measure time and cost; one heavy docker job at a time.

## Closed

Archived 2026-12-14 at the operator's word. A working note of the Setup A/B study, idle since 2026-11-10; its harness left experiments in 89b895005 and its data (47 GB) stays in /home/marius/work/claude/setup-ab-data. The result is kept in setup-a-b-eval-codescout-vs-bare-vs-full-stage-3-complete; what ran, the methodology facts and the open items are kept in the three setup-a-b-study entries of the same names.
