---
kind: entry
status: dropped
title: 'session-bridge git hooks: Not verified'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Verified instead: the full claude-plugins `tests/run-all.sh`, run as `cd <worktree> && bash tests/run-all.sh` on `94fb03e`, printed "All suites passed" (session-bridge git hooks 85 passed, 0 failed).

claude-plugins `tests/test-pre-push-guard.sh` looked RED (25 passed, 6 failed, the "parity:" cases) when run from this codescout session with the codescout checkout as cwd. It is NOT red: run from inside the claude-plugins worktree (`cd <worktree> && bash tests/test-pre-push-guard.sh`) it is 31 passed, 0 failed. Cause: `run_hook` runs the guard in the CALLER's cwd, and the guard's force-push check (is the remote sha an ancestor of the local sha) cannot see claude-plugins commits from another repository, so every case reads as a force-push. Lesson: run claude-plugins suites with `cd <worktree> &&`, never with the codescout cwd. The suite is fragile to the caller's cwd (it could `cd "$REPO_ROOT"`); not filed. claude-plugins `main` is now `819d283` (moved from `5c75bf0`).
`shellcheck` is not installed; the hooks ran only inside tests, not in a real repo; codescout `pre-push` lines 305-944 not read (only 137-305 and the header); the claim "no lane runs the prepare-commit-msg shell suite" rests on a grep of `scripts/gate.sh`, `.github/`, `tests/*.rs`, `scripts/*.py`. The gate for `c998815fb` ran on the older base `ed25461dd`.

**Part of:** [[session-bridge-git-hooks-generic-core-state-todo-updated]]

## Closed

Archived 2026-12-14 at the operator's word. The work is finished: trailer adoption landed as c998815fb, the claude-plugins side is merged, the operator kept codescout's own pre-push guard (2026-11-17), and the last three commits carry a Session-Id trailer (checked 2026-12-14). The three open questions for the maintainer are filed in runtime/residuals (entry 2026-12-14-session-bridge-git-hooks-three-questions-for-the-maintainer).
