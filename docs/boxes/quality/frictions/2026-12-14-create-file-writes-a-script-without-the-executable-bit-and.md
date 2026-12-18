---
kind: entry
status: fixed-verified
title: create_file writes a script without the executable bit, and the answer says nothing about the mode
closed: 2026-12-18
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 5096a360-12a5-4ffd-b225-3ed00704000f
severity: low
status_since: 2026-12-18
tool: create_file
---

## Fixed 2026-12-17

Branch `fix/friction-wave-6`, commit 56c9866d6, merged into experiments at f79de2890. A new file whose content starts with `#!` gets the execute bit on each read bit (644 becomes 755), and the answer carries one `note` line that names `chmod -x` as the way back. An overwrite keeps its mode, and a file with no `#!` is unchanged. The tool description teaches the rule. Tests: `create_file_makes_a_new_script_executable_and_says_so`, `create_file_leaves_a_file_without_a_shebang_not_executable`. Not yet re-measured with scripts/friction-probe.py.

## Evidence (auto)

- row 607951 · memory · - · 2026-12-14 18:48:07.479 · memory topic cap: write to 'conventions' would grow the topic from 7652 B to 8280 B, over the 8192 B this project allows (`topic_cap_bytes` in [memory] of .codescout/project.toml); a write that does n

## Closed

Remeasured 2026-12-18 on usage.db: row 625427 (build 43db9a28c, holds 56c9866d6) is a create_file whose content starts with #!; its answer carries the note "executable: the content starts with `#!`; `chmod -x` undoes it". Evidence is the logged row, not a scripts/friction-probe.py run: the probe counts errors and cannot show a success output.
