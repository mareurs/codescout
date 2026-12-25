---
kind: entry
status: fixed-verified
title: gate.sh finds a missing pytest, rust-analyzer or go only after 40 minutes
closed: 2026-12-25
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-20 inbox -> fixing codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
- '2026-12-25 fixing -> fixed-verified codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
session: 53442150-b8fe-42da-8e11-5db8672645c2
severity: low
status_since: 2026-12-25
tool: run_command
---

On a machine restored from a backup (2026-12-20) the gate ran 42 minutes and ended red for causes that a start-up check would name in seconds: the Python lane needs pytest (exit 2, "Missing Python test dependencies" printed at the very end), nine tests need rust-analyzer on PATH (it sat in ~/.rustup/toolchains/<v>/bin, not on PATH), and the gopls hover test needs the go command (it skipped only when gopls was missing). Each red cost one more gate run of 22 to 42 minutes. A preflight in scripts/gate.sh that names the missing pytest, nextest and rust-analyzer before the lanes start would have saved two runs. The go case is fixed (7c3be5ba9). Worked around with a venv at ~/.cache/codescout-gate-py and PATH in the gate command; nothing in the repository records that.

## Now

Fix landed, waits for a field case. Verified 2026-12-21 at HEAD 523642634: the go-missing skip is 7c3be5ba9; the preflight that names a missing pytest or rust-analyzer before the lanes (exit 2 before the lease) is 47cc645f2 (scripts/gate.sh:90-109) and the nextest preflight is at gate.sh:78-82; test F2b, tests/gate-slot.sh:310-333, asserts exit 2 for a missing pytest and for both missing. No replay was possible: pytest and rust-analyzer are both present here and the gate runs cargo. Residual: CODESCOUT_GATE_TOOLS_PREFLIGHT=off bypasses the check. Close on a real gate run on a machine that lacks one of them.

## Closed

Replayed 2026-12-25 on `scripts/gate.sh` at 74c0b89f8: `PATH=<stub folder> bash scripts/gate.sh --check`, where the folder holds a `python3` without pytest, no `rust-analyzer`, and a stub `cargo` that reports any lane call. Answer: exit 2 after 0.07 s, `refusing to start: 2 tool(s) a lane needs are missing`, with pytest and rust-analyzer named, each with its remedy. No lane was reached.
