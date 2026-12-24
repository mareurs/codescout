---
kind: entry
status: done
title: 'codescout-consumer-boundary: ''an unknown codescout tool asks'' contradicts the trusted-mode ruling'
closed: 2026-12-24
created: 2026-12-05
entry_kind: friction
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** My plan for the consumer's agent-gate said that in trusted mode a `mcp__codescout__*` tool not on `TRUSTED_TOOLS_WITH_WORKSPACE` should ask. The code and its test record the opposite, on purpose: `external consumer:src/agent-gate.ts:39-44` says "The operator ruled that project agents are a special profile with rights on every project they follow. Every `mcp__codescout__*` tool then runs without a question", and `external consumer:tests/agent-gate.test.ts:1469` is named "trusted: every codescout tool runs free with no decision". That test runs and passes on this machine (`NO_FREE_TMP` does not skip it). The real gap is narrower: at `external consumer:src/agent-gate.ts:822` a tool not on the list runs free AND unpinned, so a future tool with a `workspace` parameter acts on codescout's active project.

**What I did:** Revised the plan. "Free" stays, as the ruling says. The fix is only about pinning: detect a tool name the gate does not know (a contract test against the live binary, and at run time `mcpServerStatus()`), and the operator decides what an unknown name does (pin, ask, or refuse).

**Worth keeping:** Before proposing a change to a gate rule, read the gate's test names: here they record operator rulings, and a rule that reads as a bug can be a decision.

## Closed

Learned: the rule or the fact is written where the evidence points. Cited by lesson [[2026-12-05-codescout-consumer-boundary-read-the-consumer-s-code-path]].

Evidence: [[2026-12-05-codescout-consumer-boundary-read-the-consumer-s-code-path]]
