---
kind: entry
status: dropped
title: 'Hint channel slices 1-2: Live check after the merge (2026-11-05, this session, /reload-plugins, no cold start)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 edited:title codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- `/reload-plugins` re-read `codescout-companion@sdd-misc-plugins` from `~/work/claude/claude-plugins/codescout-companion` (the main checkout), and the hook was active at once in the running session. What a cold start reads (working tree or cache) is still unmeasured.
- One real `edit_code replace` on a scratch TypeScript file (worktree, deleted after) gave the first product-path relocation: the visible result had no `advice`, and a system-role message `PostToolUse:mcp__codescout__edit_code hook additional context: [cs-verified] ...` arrived. n=1, one model, not a measurement of the model's behaviour.
- What makes `verified:true` (read in `src/tools/symbol/tests.rs`, `callers_check.rs`): a replace that CHANGES THE SIGNATURE and a call in ANOTHER file. A body-only edit carries no advice and no hint (tests `..._body_only_edit_carries_no_advice`); a signature change with the caller in the same file gave `verified:false` (TypeScript cannot prove absence), and the hook left that advice in the result, as designed.

**Part of:** [[harness-delivered-hints-slices-1-and-2-state-and-resume]]

## Closed

Archived 2026-12-14 at the operator's word. A live check of 2026-11-05 with one real edit, one model (n=1); the product-path measurement that followed was run and stopped (see slice-4-cs-verified-product-path-measurement-stopped).
