---
kind: bug
status: open
title: RECORDER_SCOPE says "codescout MCP calls only" beside totals that now include door rows
tags:
- cluster/doc-contradicted-by-code
opened: 2026-11-19
severity: medium
unverified: The wording was never changed and no test pins a fixed wording yet; the fix direction (name call:<tool> rows, or filter the totals) is not decided.
---

# BUG: RECORDER_SCOPE says "codescout MCP calls only" beside totals that now include door rows

## Summary

`usage::RECORDER_SCOPE` states that `usage.db` holds "codescout MCP calls only". From the moment the door-usage branch lands, `codescout call <tool>` writes a `call:<tool>` row for every call it makes, and the readers that print the scope label beside a total (`doctor://tool-usage`, the dashboard `/api/usage` and its header, `scripts/probe_tool_surface.py`) add those rows into the total. The label is then false for the number it sits next to. A reader who takes "MCP calls only" at its word attributes door calls to MCP sessions.

## Class fit

The cluster `doc-contradicted-by-code` is "documentation denies a capability the code has since gained". Here a constant string and the docs that quote it deny that `usage.db` records anything but MCP calls, and the code has since gained a second writer (the door, `src/usage/door.rs`). It differs from the class's other members in that the denying text is a code constant that tests assert verbatim, so it cannot be corrected by editing prose alone.

## Symptom (Effect)

`doctor://tool-usage` returns `scope: "codescout MCP calls only; native harness tools (Read, Grep, Glob, Bash, Agent, WebFetch) are not recorded"` and a `total_calls` that includes every `call:doc` row. The dashboard header prints the same scope under a total summed over `by_tool`, which also includes `call:doc`. `probe_tool_surface.py` prints `count is a FLOOR; MCP calls only, so native Bash/Read/Edit are invisible.` after a `N calls` figure that includes door rows.

## Reproduction

Not run against the built binary for the label itself; read from the code and from the Task 3 audit (rows 13, 14, 18), which ran the readers against a scratch `usage.db` holding one real `call:doc` row made by the built binary. To reproduce: in a project with an existing `.codescout/usage.db`, run `codescout call doc '{"action":"find","kind":"spec"}'`, then read `doctor://tool-usage` or `/api/usage`: `tools[]` lists `call:doc`, `total_calls` counts it, and `scope` still says MCP calls only.

## Environment

Branch `feat/door-usage-20261118` (after Tasks 1 and 2). On `experiments` before this branch there is no door writer and the label is true.

## Root cause

The scope text was written when the MCP server's recorder was the only writer of `tool_calls`. The door-usage change added a second writer (`src/usage/door.rs::record_call`, called from `src/cli/call.rs::call_tool`) and the controller ruled that the wording stays as is in that branch, because it is pinned in about seven places (list below), so changing it is a multi-surface edit. Measured 2026-11-19 with the `grep` tool for `codescout MCP calls only` and `RECORDER_SCOPE` over `src/`, `tests/`, `docs/`, `scripts/`, `.claude/`.

The wording is pinned at:

- `src/usage/mod.rs:15` the constant `RECORDER_SCOPE` (its doc comment at `:9-14`).
- `src/mcp_resources/tool_usage.rs:9` and `:78-80` (module and `Report` docs), `:159` (attaches the constant to the report), `:421-424` (`EXPECTED_SCOPE`, a copy of the full text) and `:453` (`starts_with("codescout MCP calls only")`).
- `src/dashboard/api/usage.rs:29` attaches it to `/api/usage`; `src/dashboard/routes.rs:323` and `:327` assert it (equality and `starts_with`).
- `docs/manual/src/concepts/tool-usage-doctor.md:31` and `:56`.
- `.claude/skills/analyze-usage/SKILL.md:260` and `:391` ("same wording as `usage::RECORDER_SCOPE`").
- `scripts/probe-native-tool-usage.py:5` and `scripts/probe_tool_surface.py:27` and `:262`.
- Older records that quote it as history: `docs/issues/2026-09-01-tool-call-recorder-cannot-see-the-arm-under-evaluation.md` (lines 17, 144, 204, 220, 248, 252) and `docs/trackers/codescout-usage-hookify.md:400`.

The surfaces that print the label beside a total: `doctor://tool-usage` (`src/mcp_resources/tool_usage.rs`), the dashboard (`src/dashboard/api/usage.rs`, rendered by `src/dashboard/static/dashboard.js`, whose header total is `usage.total_calls` at `:187`), and the footer of `scripts/probe_tool_surface.py` (`scope: N calls ... MCP calls only`, N including door rows).

## Evidence

The Task 3 audit, `.superpowers/sdd/2026-11-18-door-records-usage/task-3-audit.md`:

- Row 13 (`doctor://tool-usage`): "`scope` (`RECORDER_SCOPE`) says 'codescout MCP calls only', which is no longer true of the counts", marked not changed.
- Row 14 (`src/dashboard/api/usage.rs` and `dashboard.js`): "the header total sums every row including door rows; `scope` says MCP calls only", class (c) (must change).
- Row 18 (`scripts/probe_tool_surface.py` `usage()`): "The footer prints `scope: N calls ... MCP calls only` with N including door rows".
- "Open" item 1 names the text, the seven pins and the decision to leave it.

## Hypotheses tried

N/A. The mechanism is a known consequence of adding a writer; the open question is which fix to take.

## Fix

Two directions, to be chosen by a person:

1. Name the second writer in the text ("codescout MCP calls and `codescout call` door calls, recorded as `call:<tool>` rows; ..."), and update every pin above in one change: the constant, `EXPECTED_SCOPE`, both `starts_with` assertions (they pin the prefix, so the prefix must change too or the new text must keep it), the manual page, `SKILL.md` and the two probe scripts. Keep one wording across them, as the 2026-09-01 record required.
2. Keep the text and filter the totals: make `total_calls`, the dashboard header total and the probe footer exclude `call:%` rows (`is_door_tool_name` in `src/usage/door.rs` already tells the two apart), and show door rows apart. This keeps the label true but hides door use from the headline.

Not fixed yet; no fix commit.

## Tests added

None yet. A fix needs a test that fails while the label and the total disagree: a scratch `usage.db` with one `call:doc` row, and an assertion that either the scope text names door rows or the total excludes them.

## Workarounds

Read `tools[]` (door rows carry the `call:` prefix) instead of trusting `total_calls` plus `scope` together.

## Resume

Decide direction 1 or 2 with the controller. For direction 1, start at `src/usage/mod.rs:15` and the seven pinned places above, and run `cargo test --lib mcp_resources::tool_usage` and `cargo test --lib dashboard` after the change.

## References

- `.superpowers/sdd/2026-11-18-door-records-usage/task-3-audit.md` (rows 13, 14, 18; Open item 1)
- `docs/issues/2026-09-01-tool-call-recorder-cannot-see-the-arm-under-evaluation.md` (the origin of the label)
- `src/usage/door.rs`, `src/cli/call.rs` (the second writer)
