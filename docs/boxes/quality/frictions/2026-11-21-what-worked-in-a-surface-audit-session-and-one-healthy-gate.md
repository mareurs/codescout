---
kind: entry
status: wontfix
title: What worked in a surface-audit session, and one healthy gate (keep these; do not rank them as frictions)
closed: 2026-11-28
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-28 inbox -> wontfix codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: low
status_since: 2026-11-28
tool: run_command
---

**Observed 2026-11-21, session 150acfa9. The operator asked for the calls that felt good as well as the frictions.** This entry is not a friction by the admission rules. It records what to keep, so a later fix of a neighbour does not remove it. Close it `not-a-friction` after reading, or move it to a wins tracker.

## Kept me at one call

- **`read_file` heading miss.** `error: heading '## Now' not found` came with `available headings:` and line numbers. Three misses, three exact second calls. This is the shape I want from every miss (`memory(read)` over the budget and a bare `0 matches` from `grep` do not have it).
- **`read_file(headings=[…])`.** Two sections of one entry in one call, in order.
- **`unfiltered_output` on a pipeline.** `git status --short | awk … | head -40` kept the 347 raw lines as `@cmd_…`. Two later questions (the dates of the untracked bug files, the count per directory) ran as `grep … @cmd_…` with no second `git status`. I want more of this: the same handle from `codescout box <key>`, with a hint that names the hidden sections.
- **`codescout box` (root).** One call gave branch, head, `dirty paths: 346`, the 6 collections with hot counts and the python environment.
- **`codescout box frictions recent --all-sessions --since …`.** Families with counts and row ids, then 115 runs of failures with no success between them, per session. It answers "where do sessions lose calls" without SQL.
- **`codescout box frictions note`.** JSON on stdin through a quoted heredoc took a markdown body with backticks and quotes with no escaping trouble; it printed look-alike entries and bugs, and it committed the entry by itself (7 notes, 7 commits, no touch of the shared index by me).
- **`list_sessions` (session-bridge).** 10 Claude sessions and 2 Codex threads in this checkout, each with `status=busy|idle`, and a `Scope:` line that says what the listing cannot see.
- **The hot view in the session-start hook.** I knew the 6 collections and their newest entries before the first call.

## One healthy gate

`il3_pipe_to_trimmer` refused a command of the form `cd …; for …; do …; done; echo …; git ls-files … | grep -v / | head -200 | xargs stat … | cut … | sort | uniq -c`. The refusal quoted the exact pipeline at fault. I recovered in one call. Two costs remain: the refusal is two text blocks of about 3.3 KB for a rule that fits in one line ("no `;` list before a trimmed pipe"), and my recovery dropped the last statement (a histogram of file times) in place of rewriting it, so the gate cost me one measurement.

## Wanted, in order of value to this session

1. Every over-budget or empty answer names what it holds and what it searched (headings, sections, scope), as the `read_file` heading miss does.
2. `codescout box <key>` prints the acting part first: verbs, statuses, hot view; history last.
3. A verb answers `--help`.
4. `codescout box` (root) also prints the live sessions in the checkout and the count of untracked files per top directory. In this session those two facts needed 3 more calls, and they were the two that explained the state of the repository (10 sessions; 293 bug files never committed).

## Evidence (auto)

- row 388704 · run_command · il3_pipe_to_trimmer · 2026-11-21 09:22:55.471 · IL3 violation — piped `git ls-files --others --exclude-standard . | grep -v / | head -200 | xargs stat -c '%y' | cut -c1-13 | sort | uniq -c` to a log-trimmer, and the capture cannot be spliced into t

## Closed

The entry says itself that it is not a friction by the admission rules ('Close it not-a-friction after reading'). It records what worked, and the body names no failing call. Close as not-a-friction, not as already fixed.
