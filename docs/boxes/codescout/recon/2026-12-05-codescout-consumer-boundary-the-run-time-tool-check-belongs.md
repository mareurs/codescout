---
kind: entry
status: done
title: 'codescout-consumer-boundary: the run-time tool check belongs at the gate''s chokepoint, not in mcpServerStatus'
closed: 2026-12-24
created: 2026-12-05
entry_kind: friction
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Decision [[2026-12-05-codescout-publishes-a-versioned-read-contract-for-box]] proposed a run-time check that compares `mcpServerStatus()` names with the gate's names when a project agent starts. The SDK reports a server status of `'connected' | 'failed' | 'needs-auth' | 'pending' | 'disabled'` (`sdk.d.ts:1368`), so at start the list can be pending, and the check races the first tool call. The gate's `canUseTool` already sees every call (`consumer/src/agent-gate.ts:822`); today a name outside `TRUSTED_TOOLS_WITH_WORKSPACE` runs free and unpinned, which covers both the known no-`workspace` tools (`get_guide`, `onboarding`, `workspace`) and an unknown name, with no way to tell them apart. Also: there are two copied lists (`TOOLS_WITH_WORKSPACE` at `agent-gate.ts:116` and `TRUSTED_TOOLS_WITH_WORKSPACE` at `:131`, both "read from tools/list, 2026-11-30"), and `tests/history-source.test.ts:7-8` reads captured `--json` fixtures, which cannot fail when the live output changes.

**What I did:** Revised the decision: a full list of known codescout tool names, checked at the chokepoint in `canUseTool`; one contract test checks both workspace lists, the known-name list and the keys `history.ts` reads from `box decisions --json` / `box timeline --json`, against the live binary. `~/.cargo/bin/codescout` is a symlink to `target/release/codescout`, which every release build replaces without the consumer's tests running, so the run-time chokepoint check and `schema_version` are still needed.

**Worth keeping:** A run-time check on every call goes in the function every call passes, not in a start-up snapshot.

## Closed

Learned: the rule or the fact is written where the evidence points. Cited by lesson [[2026-12-05-codescout-consumer-boundary-read-the-consumer-s-code-path]].

Evidence: [[2026-12-05-codescout-consumer-boundary-read-the-consumer-s-code-path]]
