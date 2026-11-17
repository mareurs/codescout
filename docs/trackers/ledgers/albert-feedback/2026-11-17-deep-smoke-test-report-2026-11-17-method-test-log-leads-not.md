---
kind: entry
status: open
title: 'Deep smoke test report 2026-11-17: method, test log, leads not filed and subagent flow (batch 2026-11 part 2)'
build: afac1bb72
created: 2026-11-17
entry_kind: note
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
status_since: 2026-11-17
surface: whole tool surface, smoke test
---

Source: Albert's batch `albert-feedback-2026-11-part2`: `deliverables/smoke-test-report-2026-11-17.md` and `test-log.md`. Both are kept as received in `docs/trackers/albert-feedback/batch-2026-11-part2/`. This note holds what the findings do not say.

**Build and scope.** Build `afac1bb72` (clean), branch `experiments-albert`, client Claude Code, project: the codescout repository and its throwaway fixtures under `tests/fixtures/`. The semantic index was 662 commits behind HEAD on purpose, so `semantic_search` ranks are stale; only behaviour that misleads beyond that was counted.

**Method.** A main session did a direct pass over `workspace`, `symbols`, `grep`, `tree`, `read_file`, `semantic_search`, `references`, `call_graph`, `memory`, `doc`, `index`, `run_command` (including background and wake), `edit_code` (rename, remove, replace), `edit_file` and `create_file`. Three subagents added a read-only explorer (33 calls), hostile and boundary inputs on read tools (106 calls), and the same on write tools, confined to one throwaway fixture (105 calls). A finding was filed only if the agent that filed it reproduced it on this build with the call shown. The duplicate check covered `docs/issues/` (including `archive/`) and `docs/trackers/frictions/`.

**Test log summary.** Pass: build (4m17s, `version` reports the SHA, not dirty), connect (A-003 in part 1), `run_command` (buffers, head and tail summaries, background job and wake; `cat` on source is blocked with a clear hint), and an incremental index build that resumed after a cancel and restart (chunks 131,538 to 139,730, no reset). Not run: `onboarding`, `cutover plan` on a catalog copy, `B-1..B-13` (Albert did not find the list), 1 MB replacement strings, `@file_*` buffer overlap, `index build` and `reindex` (auto-index is off on purpose), Windows paths, language servers other than Rust and Python under load, `ask_session`, the Python test suite (no `pytest` in the fixture's environment).

**Reported by subagents and not repeated by the main tester, so not claimed.** Each is a lead to check, not a finding:

- `edit_file` structural gate allows a body rewrite that re-sends the `def` line.
- `edit_code insert`: blank-line spacing, and `insert` into an empty file answers `symbol not found` with no hint.
- `call_graph` at default depth fails with LSP -32801 until `max_depth=1`.
- `references` answers a bare "Broken pipe (os error 32)" after a timeout.
- The `[cs-hint]` "Use edit_code for structural edits" fires twice on one call.
- `read_file` line-range gate needs `force`.
- `semantic_search` returns sliver chunks (`}`, `#[tokio::test]`).
- `doc(find, limit=100000)` returns all rows with no clamp notice.
- `read_file` accepts `../` and absolute paths outside the root (probably by design).
- `call_graph(max_depth=0)` prints `0 edges` (degenerate input).

**Not a defect.** `run_command grep -rn <word> src` is not blocked. The Iron Laws block `cat`, `sed` and `awk` on source, not `grep`; the tester's brief assumed otherwise. A subagent's report that `references` and `call_graph` resolved a relative path under a fixture while `symbols` resolved at home was produced while the main tester had a fixture activated; A-010 and A-011 explain it.

**Subagent flow (harness and plugin, not codescout bugs).**

- The reporting skill `codescout-companion:reconnaissance` loaded in all three subagents. It is written for a main session (session-log tracker, `append_entry`, a `.buddy` marker, a counter) and runs about 150 lines; the brief overrode its destination. A short subagent variant would fit.
- codescout tools are deferred for subagents. All three needed a `ToolSearch select:` round trip before the first call.
- A-105 regression check: `run_command` worked in both general-purpose subagents. Companion 1.22.3 holds.

**Privacy scan (Albert's).** On 2026-11-17 a scan for absolute paths, home-directory prefixes, e-mail addresses, host names, ports and secret words ran over every `.md` file except `raw/`. The remaining hits were the branch name `experiments-albert`, the word "localhost" in `environment.md`, and the words "tokens" and "secrets" in the rule text of `index.md`.
