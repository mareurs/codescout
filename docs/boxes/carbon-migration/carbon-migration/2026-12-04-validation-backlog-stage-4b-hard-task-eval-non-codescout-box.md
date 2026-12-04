---
kind: entry
status: open
title: 'Validation backlog: Stage 4b hard-task eval, non-codescout box + S2 gate, and cross-harness smoke'
created: 2026-12-04
entry_kind: residual
log:
- '2026-12-04 open created codescout:anonymous'
status_since: 2026-12-04
---

**What happened or what I chose:** Four external validation steps remain before locking the full v2 scope:
1. **Stage 4b A/B eval (existential gate):** Compare `bare` vs `codescout --profile code-intel` (5–6 compound tools, <8 KB schema, zero hard-deny hooks, zero policeman guards) on 10–12 hard multi-file tasks (`30–70%` bare failure rate). Kill/pivot if cost >1.3x bare without >= +10% pass rate.
2. **External `box` + S2 gate:** Run `box` on a non-`codescout` repository for 20+ sessions (filtering out automated hook/builder traffic) and evaluate the S2 gate (`laws` delivery at edit: >=50% coverage at <=2 KB/session).
3. **Cross-harness smoke:** Run 5 identical multi-file tasks across Claude Code (`ToolSearch`), Antigravity CLI (`call_mcp_tool` lazy MCP), and Codex without `PreToolUse` hard-denies to measure spontaneous adoption and error rate.
4. **Dec 11–12 runtime evals:** Close the scheduled `IL-1`, `IL-2`, and worktree-guard post-relaxation measurements in `runtime/runtime`.

**Why it matters later:** `usage.db` (`284,765` rows) covers only `codescout` itself, and Stage 3 (`setup-ab-eval.md`) only measured easy ceiling tasks (`2.1x–5.9x` cost). These four gates close the remaining blind spots.
