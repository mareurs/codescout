---
kind: entry
status: open
title: 'SRI-6: Two-representations-one-truth seams'
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-6
**Task:** Two-representations-one-truth seams (prompt surfaces, dual symbol source)
**Status:** open

## SRI-6 — Two-representations-one-truth seams

**Why:** prompt-surface triplication (3 surfaces, manual `ONBOARDING_VERSION` bump) and the dual symbol source (`symbols()` silently swapping LSP↔tree-sitter mid-session) are the same defect shape: two representations, one truth, drift silent. The gate reorder showed the winning remedy shape — make the default path end in the consistent state, don't add a checker.

**Shape:** per seam, find the single-source-of-truth restructure rather than another drift test. For symbols: at minimum, name the active source in the response so the swap is observable.

**Acceptance:** each seam either derives from one source or loudly names which representation answered.


**Named instances** (add to this list rather than opening a sibling task):

1. *Prompt-surface triplication* — 3 surfaces, manual `ONBOARDING_VERSION` bump. The original motivating case.
2. *Dual symbol source* — `symbols()` silently swapping LSP↔tree-sitter mid-session.
3. **`src/prompts/README.md`'s own figures, fixed 2026-09-01.** § *Surfaces* read `57,148 / 48,627 as of 2026-08-18` and § *The tool-surface budget* read `6,528 characters across 24 pinnable tools`; measured live the same day, the surface was **54,976 / 47,549** and the injection **3,818 across 23**. Wrong on five numbers, in a file whose own § budget section warns about exactly this. Remedy applied was the one this task prescribes — not a drift checker but a pointer to the deriving command (`cargo test --lib tool_surface_report_lengths -- --nocapture`), so the next reader re-derives instead of re-citing.
4. **`param_probe`'s `Spec::required` table vs the advertised schema** — closed by [[2026-11-25-sri-9-action-schema-guard-required-params-must-be-advertised:SRI-9]]. The `required()` helper stated what each action needs while the schema stated something different, and `graft` lived in the gap for as long as both existed. Note the remedy shape: the fix asserted the two existing representations against each other rather than adding a third.
