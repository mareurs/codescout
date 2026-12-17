---
kind: entry
status: promoted
title: codescout publishes a versioned read contract for box decisions and timeline; the external consumer tests it against the live binary
closed: 2026-12-07
created: 2026-12-05
entry_kind: decision
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-07 open -> promoted codescout:75840d0b-294c-4395-8871-c0310db04460'
status_since: 2026-12-07
---

**What happened or what I chose:** Proposed on 2026-12-05, revised the same day by reconnaissance ([[2026-12-05-codescout-consumer-boundary-an-unknown-codescout-tool-asks]], [[2026-12-05-codescout-consumer-boundary-a-live-tools-list-probe-measured]]).
- codescout side: `codescout box decisions --json` and `codescout box timeline --json` gain a `schema_version`. Today the top-level keys are `shown, verb, at, boxes` and `shown, verb, scope, since, items`, with no version (checked 2026-12-05).
- codescout side: the lifecycle edges the external consumer needs (`rests_on`, `supersedes`) come from the JSON output. Today `consumer/src/sources/history.ts:11-14` reads each entry file and parses its `**Rests on:**` line, so the external consumer depends on the body text format, not only on the CLI. Before a new verb is built, name which IRON LAW item it costs; extending the existing `--json` output is the first choice.
- external consumer side: a contract test starts `~/.cargo/bin/codescout start`, runs `tools/list`, and fails when a tool name or a tool's `workspace` parameter differs from the lists in `consumer/src/agent-gate.ts`. Make it fail once first (add a fake name to the expected set).
- external consumer side: trusted mode stays "every codescout tool runs free" (operator ruling, `agent-gate.ts:39-44`, test `agent-gate.test.ts:1469`). A run-time check compares `mcpServerStatus()` tool names with the names the gate knows; the operator decides what an unknown name does (pin, ask or refuse). `McpServerStatus.tools` gives no `inputSchema`, so only names can be checked at run time.

**Revision 2026-12-05 (reconnaissance, [[2026-12-05-codescout-consumer-boundary-the-run-time-tool-check-belongs]]):** Drop the `mcpServerStatus()` check: the SDK can report the server as `pending`, so a start-up snapshot races the first call. Instead the gate keeps a full list of known codescout tool names and checks each call in `canUseTool` (`consumer/src/agent-gate.ts:822`), where an unknown name today runs free and unpinned. One contract test against the live binary checks `TOOLS_WITH_WORKSPACE`, `TRUSTED_TOOLS_WITH_WORKSPACE`, the known-name list, and the keys `consumer/src/sources/history.ts` reads from `box decisions --json` and `box timeline --json` (today `tests/history-source.test.ts` reads captured fixtures, which cannot fail on drift). The run-time check and `schema_version` stay, because `~/.cargo/bin/codescout` links to `target/release/codescout`, which a release build replaces without the consumer's tests running. Confidence for the chokepoint check: high.

**Operator ruling 2026-12-05:** in trusted mode, a codescout tool name that the gate does not know is pinned to the repo (the same treatment as a known tool with a `workspace` parameter called without one). It still runs without a question.

**Progress 2026-12-05:**
- external consumer `4393fd1`: `CODESCOUT_TOOLS` (20 names) and the trusted branch pins a name not on it; test red then green. `6ec84e2`: `tests/codescout-contract.test.ts` checks the three tool lists and the `--json` keys `history.ts` reads against the live binary; six mutations each failed at the named assertion; it skips with a reason when the binary is missing. Verified here: 2 pass, 0 skipped.
- codescout `37ce43b24`: `READ_SCHEMA_VERSION = 1` printed as `schema_version` by `decisions`, `decisions --at` and `timeline`; a test pins every key set (mutation on `by_box` failed with the read-contract message). Released 2026-12-05 (`./scripts/rb.sh`, exit 0): the live binary prints `schema_version: 1` for all three shapes, and the external consumer contract test still passes on it (2 pass, 0 skip).
- Correction to the brief: in trusted mode `onboarding` always asks, and `workspace activate` with a relative path asks; only `get_guide` and the other `workspace` actions run free. Unchanged.
- external consumer `8802ce1`: `boxJson()` in `tests/codescout-contract.test.ts` asserts `schema_version === 1` for `decisions` and `timeline`; each assertion was mutated to 2 and failed at its own message. `decisions --at` is not asserted, and no external consumer source reads it. The operator ruled that it should: `consumer:c33fa6b` (2026-12-06) makes `src/sources/history.ts` give a repository an error row when `schema_version` is present and is not `SCHEMA_VERSION` (1); output with no `schema_version` reads as before. So raising `READ_SCHEMA_VERSION` here shows an error in the consumer's History view until the consumer's parser and `SCHEMA_VERSION` follow.
- Progress 2026-12-06: `box decisions --json` now carries `rests_on` and `supersedes` (arrays of local keys in written order, deduplicated, self omitted; empty `[]` for non-decision kinds like laws), keeping `schema_version: 1` as an additive extension (`src/librarian/lifecycle/timeline/mod.rs`, `src/cli/boxes/timeline.rs`, pinned by `the_read_json_of_decisions_and_timeline_carries_its_schema_version_and_pinned_keys` and `decisions_json_carries_rests_on_and_supersedes_for_decisions_and_empty_for_laws`). `timeline --json` keeps its five item kinds unchanged so `consumer`'s live contract test stays green. Next: release (`./scripts/rb.sh`) and let `consumer/src/sources/history.ts` read `rests_on` and `supersedes` from JSON instead of parsing entry bodies.

**Alternatives considered:**
- The gate derives its lists from MCP annotations. Rejected: `references`, `symbol_at`, `call_graph` and `search_by_description` have `readOnlyHint: true` but are off `PROJECT_READ_TOOLS` on purpose; no annotation expresses "the answer cannot come from outside the repository".
- An unknown codescout tool asks in trusted mode. Rejected: it contradicts the operator ruling.

**Consequences:** Easier: a change in codescout output or tools turns a test red instead of a silent miss. Harder: codescout must bump `schema_version` on a breaking change, and the consumer's test needs the binary installed.

**Change scenario absorbed:** codescout merges or renames tools for `--profile code-intel`, or changes the `--json` shape; the consumer's contract test fails before an agent runs a tool unpinned (`agent-gate.ts:822`).

**Revisit when:** the Agent SDK exposes input schemas in `mcpServerStatus()`, or the external consumer stops reading codescout through the CLI.

**Confidence:** high for the contract test; high for the run-time name check, which moved to the `canUseTool` chokepoint and landed (`consumer:4393fd1`); medium for the lifecycle edges in `--json`.

**Scope:** Covers the read contract and the gate's knowledge of codescout tools. It does not decide what an unknown tool name does; the operator decides that.

**Unanchored:** no code implements it yet; the live `tools/list` matched the gate's 17 tools on 2026-12-05.

**Why it matters later:** It is the first boundary work. It comes before Box v2's `ready --claim`, composite templates and `freeze`.

**Dependency reported 2026-12-06 (by session consumer-bb, verified against source 2026-12-06):** the consumer's rulings design (`consumer:7e44971`, `docs/boxes/consumer/design/2026-12-06-rulings-a-rule-row-closed-as-write-now-or-contradicts.md`) relies on this behaviour: after the derived-index opt-in, `box new` writes the readmes and commits nothing (`src/cli/boxes/new.rs:1080-1149`); until that commit, `add` writes the entry file without committing it (`src/cli/boxes/commit.rs:571-576`, `uncommitted_readme`); after it, `add` commits only its own entry from a private index (`src/cli/boxes/commit.rs:578-615`); and `box decisions --json` reads the working tree directly so it lists an uncommitted entry too (`src/cli/boxes/timeline.rs`). A change to any of these is a contract change for the external consumer.

## Closed

**Promoted to:** [[2026-12-07-codescout-publishes-a-versioned-read-contract-for-box]]
