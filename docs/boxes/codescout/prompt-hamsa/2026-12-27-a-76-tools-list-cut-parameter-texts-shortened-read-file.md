---
kind: entry
status: open
title: 'A-76: tools/list cut: parameter texts shortened, read_file offset/limit and tree recursive leave the schema'
created: 2026-12-27
entry_kind: audit
log:
- '2026-12-27 open created codescout:ad5e0942-a8e5-49f6-b478-80972e2b1e72'
status_since: 2026-12-27
---

**Date:** 2026-12-27

**Artifact:** `tools/list`: the parameter texts of `edit_code`, `symbols`, `edit_file`, `read_file`, `tree`, `symbol_at`, `search_by_description`, `create_file`, `run_command`, `workspace`, `memory`; the descriptions of `edit_code`, `symbol_at`, `tree`. Branch `feat/mcp-surface-slim`.

**Symptom:** none observed; the operator asked for a lighter surface with no functionality lost. One text was wrong: `memory.force` named the box route that A-57 took out of the schema.

**Gap:** `python3 scripts/probe_tool_surface.py`, 2026-12-27: 14 tools, 20,784 chars, 60% prose. Many parameter texts state internals (timeouts of a count, byte floors) or repeat the tool description or the parameter name.

**Move:** (1) Shorten texts, with no parameter removed. (2) Two second spellings leave the schema and stay accepted, listed in `accepted_undeclared_params` so no "not applied" note appears: `read_file.offset`/`limit` (the method is `start_line`/`end_line`) and `tree.recursive` (the method is `max_depth`).

(3) `symbols.force_mode` and `symbols.time_budget_ms` leave the schema and stay accepted (the operator's yes, 2026-12-27): 0 calls sent either from 2026-12-14 to 2026-12-27. The message of a cut search still names `time_budget_ms`.

(4) `run_command.effect` leaves the schema (2026-12-28, [[2026-12-27-run-command-observes-what-changed-the-caller-declares]]); `effect: "read"` stays accepted and takes no snapshot. (5) An `edits[]` item of `edit_file` names its text `body`, like the top level (`content` stays accepted; 20 of 20 items that said `body` in 30 days were refused), and no longer repeats `occurrence`, `at` and `include_subsections`. `tools/list` is 17,402 chars with (4) and (5). Both ship in a later release than (1) to (3): split (b) by `codescout_sha`.

**Kept on purpose:** the injected `workspace` text (A-28: 10/10 to 8/10 without the routing clause); `symbols.path`, whose cost text is decided in `docs/superpowers/specs/2026-12-14-symbols-states-what-its-path-costs-design.md`; each `REQUIRED for action=` text (pinned by a test); `memory.project_id` (A-57: prompts teach it); `symbols.detail_level` (`offset` pages only when it is "full", `src/tools/output.rs`); in short form, the clauses that came from a bug: `reindent` for mixed indentation levels, `insert_before` needs its own heading line, `uses=?` is unknown.

**Prediction:** over the 14 days after the release: (a) `tools/list` is at least 2,000 chars below 20,784; (b) the error rate of each touched tool stays within +1.5 points of its rate over 2026-12-14 to 2026-12-27: `edit_file` 3.63%, `edit_code` 7.92%, `symbols` 1.58%, `read_file` 0.40%, `create_file` 0.92%, `run_command` 0.18%, `tree` 0.00% (85 calls); (c) no answer to `offset`, `limit` or `recursive` carries a "not applied" note. A tool that breaks (b) gets the text of the parameter named in its new errors back.

**Installed:** (1) to (3) with build e53ec9d99, 2026-12-28 01:55; (4) and (5) with build 3a53331e3, 2026-12-28 13:11 (EET). (a) holds: 17,402 chars measured on the installed binary. Check (b) and (c) from 2027-01-11.

**Eval status:** absent. Inspection plus `usage.db` before and after, as in A-57. The change of 2026-12-14 to -27 is one maintainer's workload, and `symbol_at` had 2 calls in it, so its cut cannot be checked this way.

**Confidence:** medium.
