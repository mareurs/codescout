---
kind: entry
status: done
title: 'CODESCOUT_GUARDS follow-ups of 7ef24477e: the model-facing text still says cat and sed on source are blocked, and IL-3 (pipe_refusal) is not under the switch'
closed: 2026-11-22
created: 2026-11-21
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-22 open -> done codescout:9052a7f8-b1d8-425a-ab8b-066e65511c27'
status_since: 2026-11-22
---

Reported by session 39db8aaf (stef) in the status sync of 2026-11-21, before the operator closed that session. The transcript stays resumable: `claude --resume 39db8aaf-3d15-457c-9dd6-580913e0380d` (profile ~/.claude-stef).

## Now

All three points are done.

1. The model-facing text names the mode of each gate. Done by session codescout-09 in 2eb77407d (patch-id ca75542a2ccf46289b8238844a59fa5ee5353541): `source.md` Iron Law 3, `iron-laws-detail.md`, `RunCommand::long_docs` (with a drift test), the `il3_shell_on_source` predicate, `docs/SECURITY.md`, `docs/TEAM-ONBOARDING.md` and the manual pages. The commit also fixes two false claims outside the entry: TEAM-ONBOARDING said `grep` is blocked on source files, and security-profiles.md said the source-file guidance stays active in both profiles.
2. IL-3 (`pipe_refusal`) is under the switch. Done by session codescout-fe (b6cd198c) in d8c29a25d, on the operator's ruling of 2026-11-22. Now `CODESCOUT_GUARDS=strict` gates three things: the built-in dangerous patterns, the source-file shell block and the pipe refusal. Always on: the commit-message backtick gate, the door shell-expansion gate and the `pgrep -f` gate. Project patterns in `security.shell_dangerous_patterns` hold in both modes, but not under `profile = "root"`.
3. The switch takes effect after an MCP restart (`/mcp`). This is a fact, not work.

Gate on 2eb77407d's tree before the last rebase: Rust lanes (fmt, clippy, lean, default) exit 0. The Python lane had one red, `tests/test_harness_provenance.py::test_atomic_refusal_cannot_add_peer_but_shell_failure_and_unpaired_can` (verdicts UNKNOWN in place of MINE and PEER). The same file passed 34 of 34 alone in the worktree, and the same test passed alone in the main checkout. The change touches no Python, so the red is not from it. The cause is not found: the test reads host history, which a parallel lane or a live session may change. If it returns, file a bug.
