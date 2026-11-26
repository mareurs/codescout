---
kind: entry
status: live
title: Which tool calls failed in a session, and which box verbs failed with them?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- tool-usage
---

**Measures:** **The failed calls of one Claude Code session, among them the failed runs of box verbs and of `codescout py` scripts.** It reads `tool_calls` of the project's `.codescout/usage.db` and groups the failures by tool and error family: a `call:box` row by `<key>/<verb>`, a `call:py` row by script. A run of a script verb through `codescout box` writes one `call:box` row, and a run of `codescout py` by hand writes one `call:py` row. The script a box starts writes no `call:py` row of its own. `input_json` holds `{"key","verb","args"}` or `{"script","args"}`, each argument cut at 1,000 characters. `error_msg` is `exit code N: <reason>`

**Run:** `codescout box frictions recent [--since 'YYYY-MM-DD HH:MM:SS'] [--all-sessions]`; it writes nothing. `codescout box frictions note` attaches the same rows to an entry. The script stays where it is: it is a verb of the `quality/frictions` collection: `codescout box quality/frictions recent`.

**Know before you run it:** **A missing row is not a zero.** A project with no `usage.db` gets no row, and the runs before the row was added (2026-11-21, `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md`) have none. **The reason is at most 400 characters:** a `NOT DONE` line of stdout wins (box rows), else the last three non-empty stderr lines joined with ` \| `. A verb that prints its refusal on stdout and exits 0 is a success row. A verb that exited 0 and then failed its commit step is `exit code 1: not committed: <what the step said>`. A `check` that reports findings (exit 1) is a success row, so that a finding is not read as a failed call. The tee makes the script's streams pipes, so a script that tests `isatty` sees a pipe, and a process it leaves running loses its stderr when the runner exits (through a box, its stdout too). **A `call:py` row has no stdout tail:** the `NOT DONE` rule is for `call:box` rows, and a script run by hand that prints its refusal on stdout and exits 2 is `exit code 2` with its stderr tail. The frictions box's own rows are left out of its `recent` and `note`. A row's `err_family` is guessed from the reason text by the classifier of MCP messages, so a Python `FileNotFoundError` in a verb's stderr is tagged `path_not_found`. Readers: `scripts/friction-probe.py`, `docs/boxes/quality/probes/files/2026-11-26-which-usage-db-base-rates-repeat-reads-and-zero-match-greps/probe-predicate-candidates.py`, `scripts/measure-deep-agent-baseline.py`, `residuals/measure-usage.py` and `query_stats` leave `call:` rows out, so their counts do not include these runs. `scripts/measure_buffer_misuse.py`, `scripts/measure/join.py` and `docs/boxes/quality/probes/files/2026-11-26-where-do-entry-grain-reads-land-and-does-the-reopen-trigger/probe_entry_read_grain.py` do not leave them out, and `measure_buffer_misuse.py` counts every row by `err_family`, so a verb's own error text can add to a family there

**Row source:** [`.codescout/box/scripts/quality/frictions/recent.py`](../../../../.codescout/box/scripts/quality/frictions/recent.py)
