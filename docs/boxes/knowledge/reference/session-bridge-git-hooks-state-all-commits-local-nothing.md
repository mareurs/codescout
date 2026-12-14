---
kind: entry
status: dropped
title: 'session-bridge git hooks: State (all commits local, NOTHING pushed)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

### codescout, shared checkout, branch `experiments`
- `7440c020f` A-002 fix (index-status note covers the incremental build; gate was green); `72095c62a` archive of that issue (patch-id `ac3bd64058a2`).
- `a66ee6aec` the albert-feedback ledger. `2c807e2fa` bug: the prepare-commit-msg shell suite is red since `41bfc5311` and no lane I found runs it (status open, decision needed).
- `a881108e8` + `ff9aa265d`: issue `2026-09-25-mcp-reconnect-...` Evidence subsection (2.1.325 data point), the two ledger pointer lines, and the earlier version of this memory.
- LANDED `c998815fb` (not pushed): the trailer adoption. Gate `@bg_00000021` was green (exit 0, 1842 Python passed; FMT/CLIPPY/LEAN/DEFAULT all 0). It ran on base `ed25461dd`; the 7 commits since touched only docs and memories. Committed in the worktree as `10b95e92a`, rebased to `c998815fb`, merged with `git merge --ff-only` (no new commit, so the other sessions' staged paths stayed untouched). Worktree `.worktrees/sbg-trailer-20261117` and branch `feat/session-bridge-core-trailer` are removed.
- Files in it: `scripts/session-bridge-git-hooks/{prepare-commit-msg,session-bridge-lib.sh,SOURCE,MANIFEST.sha256}` (SOURCE = `claude-plugins:257309c`), `scripts/sync-session-bridge-hooks.sh`, `tests/session-bridge-vendored-core.sh` (24 assertions), `tests/session_bridge_vendored_core_script.rs` (cargo wrapper), and `scripts/prepare-commit-msg-session-id.sh` as the adapter (identity via `publish_identity`, handed to the core through `SESSION_BRIDGE_IDENTITY_CMD`, degrades open and loud when the core is missing; keeps the codescout-only tail: bare co-author warning, `CODESCOUT_INDEX_ACK` stamping).
- Checked after the merge: `scripts/sync-session-bridge-hooks.sh --check` prints `ok: claude-plugins:257309c`. NOT yet seen: the live hook stamping a trailer on a real commit in the shared checkout (the shims in `.git/hooks` exec the tracked adapter, so the next commit is the test).
- Shell oracle `tests/prepare-commit-msg-session-id.sh` = 20 passed, 1 failed (the same known case as before the change, bug `2c807e2fa`).

### claude-plugins, worktree `/home/marius/work/claude/claude-plugins-wt-git-hooks`, branch `feat/session-bridge-git-hooks` (from `main` `5c75bf0`), NOT merged
- `43a97ba` `session-bridge/git-hooks/` (`prepare-commit-msg`, `pre-push`, `install.sh`, `session-bridge-lib.sh`, `README.md`) + `tests/test-session-bridge-git-hooks.sh`.
- `b1d2cbd` SKILL.md `announcing-changes` covers 12 gaps; issue file `docs/issues/2026-11-17-session-bridge-skill-omits-the-readme-conditions-the-receiver-side-and-ask-session.md` (open until merge + release).
- `257309c` the hook's hand-written-trailer warning now quotes the value and says "outside its final paragraph" (parity with codescout). 53 assertions pass. Full `./tests/run-all.sh` was green before this last commit (needs `npm ci --offline` in `codescout-companion` in a fresh worktree; already done there).
- `94fb03e` the generic `pre-push` shows a hold's age and reason (blob with `reason:` / `set-at:`), names the prefix push below the oldest held commit, and says a refused tag/`refs/wip` is not a branch; 53 -> 85 assertions, 6 mutation controls; README documents it and the fail-closed hold-store policy. Probe 2 after it: 296 passed / 121 failed (was 267 / 150). The vendored copy in codescout (`SOURCE` = `claude-plugins:257309c`) does not include this: the lib there is older and codescout does not use the generic `pre-push`.
- Settings (env vars with defaults): `SESSION_BRIDGE_IDENTITY_CMD`, `_TRAILER`, `_COAUTHOR_TRAILER`, `_ACK_VARS`, `_HOLD_NS`.

**Part of:** [[session-bridge-git-hooks-generic-core-state-todo-updated]]

### Closed

Archived 2026-12-14 at the operator's word. A snapshot of commit ids of 2026-09-25. The work landed: c998815fb is in experiments and scripts/session-bridge-git-hooks/ exists.
