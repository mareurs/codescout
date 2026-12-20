---
kind: entry
status: inbox
title: gate.sh finds a missing pytest, rust-analyzer or go only after 40 minutes
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
session: 53442150-b8fe-42da-8e11-5db8672645c2
severity: low
status_since: 2026-12-20
tool: run_command
---

On a machine restored from a backup (2026-12-20) the gate ran 42 minutes and ended red for causes that a start-up check would name in seconds: the Python lane needs pytest (exit 2, "Missing Python test dependencies" printed at the very end), nine tests need rust-analyzer on PATH (it sat in ~/.rustup/toolchains/<v>/bin, not on PATH), and the gopls hover test needs the go command (it skipped only when gopls was missing). Each red cost one more gate run of 22 to 42 minutes. A preflight in scripts/gate.sh that names the missing pytest, nextest and rust-analyzer before the lanes start would have saved two runs. The go case is fixed (7c3be5ba9). Worked around with a venv at ~/.cache/codescout-gate-py and PATH in the gate command; nothing in the repository records that.
