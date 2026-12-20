---
kind: entry
status: duplicate
title: 'fmt-mine refuses a file that only this session wrote: coverage gaps make every file SHARED'
closed: 2026-12-20
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:b3c513d3-1ef7-422e-b23c-a9365a090d3f'
- '2026-12-20 inbox -> duplicate codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: b3c513d3-1ef7-422e-b23c-a9365a090d3f
severity: low
status_since: 2026-12-20
tool: run_command
---

Two gate runs on 2026-12-13 (unknown-argument bug): fmt-mine REFUSED to format five files, then six, that git showed unmodified at session start and that only this session had written. Each file read "SHARED ... written by THIS session", followed by about 12 lines of `coverage gap` (unreadable Claude history directory, Codex wrappers, 18210 ambiguous relative writes). The refusal is by design, but the gaps are the same in every run, so the verdict never reaches "mine". It cost about 4 calls per run: read the diagnostics, prove ownership from `git diff --stat` and `git status`, run the printed rustfmt line by hand, run `fmt-mine --check`.
The second run was refused for a different reason (the peer's src/cli/write_lock.rs and src/server.rs), which the same wall of gaps hid at first sight.
Idea: when the only writer found is this session and git shows the path was clean at the session's first write, say "mine, with gaps" and format. Or print the verdict line first and the gaps after it.

## Closed

Duplicate of [[2026-11-22-system-fmt-mine-sh-refuses-to-format-a-file-whose-every-hunk]] (fixed-verified). fe71199f6 prints the narrow rustfmt command before the coverage-gap rows (pinned by tests/fmt-mine.sh) and 6de42b69f (12-10) fixed the suggested command. The title's mechanism is not what bundled/file-provenance.py:1484-1503 does: coverage gaps turn MINE into UNKNOWN, not SHARED. The idea to format anyway when the file is mine with gaps is a policy change, not a fix.
