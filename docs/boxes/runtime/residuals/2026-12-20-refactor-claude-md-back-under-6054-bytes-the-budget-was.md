---
kind: entry
status: done
title: 'Refactor CLAUDE.md back under 6054 bytes: the budget was raised to 6750 on 2026-12-20'
closed: 2026-12-28
created: 2026-12-20
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-20 blocked created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-28 blocked -> done codescout:f107b58b-4936-41db-8729-b751fdff8f1e'
status_since: 2026-12-28
---

**What:** the operator raised `CLAUDE_MD_BYTE_BUDGET` (`src/prompts/mod.rs`) from 6054 to 6750 on 2026-12-20, to fit the "Decision Conflicts — an Opus subagent proposes" section (`8a0e93dd0`, `b5eaae04c`) that the operator asked for. The raise was a decision for now, not a new normal: the budget test says a budget that is only re-set to the file is a ratchet that never brakes.

**Do by the revisit date (2027-01-03):**
- Move measurements, incidents and derivations out of `CLAUDE.md` into `docs/conventions/<topic>.md`, one-line pointer under the same heading (the rule is `CLAUDE.md` § What belongs in this file). Candidates: the Decision Conflicts section (the long form), the Git Workflow paragraph, Development Commands.
- Keep the pinned directive region unchanged (between `**Run \`./scripts/gate.sh\`` and `before completing any task.**`).
- Lower `CLAUDE_MD_BYTE_BUDGET` in the same commit to the new size: the test `claude_md_and_system_prompt_budgets_have_no_slack` refuses more than 200 bytes of slack. Target: back to 6054 or less.

**Done when:** `CLAUDE.md` is at most 6054 bytes and the budget says so.

## Closed

CLAUDE.md is 5811 bytes and CLAUDE_MD_BYTE_BUDGET is 5900 (97c9152b5, merged in dc279b303).
