---
kind: entry
status: dropped
title: 'Hint channel slices 1-2: After the hardening merge (2026-11-05)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 edited:title codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- Second live relocation, with the `mcp_server.name` gate in main: the real server's hook input passes the gate (one real `edit_code replace`, TypeScript signature change with a caller in another file; n = 1, one model). Recorded in the companion README and the design (`bf0a28cc6`, claude-plugins `1e985eb`).
- RELEASE HAPPENED WITHOUT THIS SESSION: another session bumped `codescout-companion` to 1.21.0 (`fac74c0`, 20:09, two minutes after my merge) and pushed main to `origin` (`origin/main` contains `fac74c0`; the remote is `git@github.com:mareurs/claude-plugins.git`). The 1.21.0 tree contains the `cs-verified-relocate.mjs` hooks.json entry, so the hook is in the release, with the consent state of open decision A as it was (relocates with or without the `CLAUDE.md` declaration). The README heading still says `(not released)`: that is now stale and was not changed (whether `release.sh` ran, and the install-record repoint, are unverified by this session).
- Load-sensitive tests: `background-wake/engine.test.mjs` fails 2 to 3 tests at machine load above about 60 (10 s timeouts) in BOTH the worktree and the main checkout, and passes 19/19 at load 32; the full `run-all.sh` can go red on that, rerun the suites alone at lower load before reading it as a regression.
- A new git worktree has no `codescout-companion/node_modules` (git-ignored): seven codex/background-wake suites fail with `Cannot find package 'ws'` until `npm ci --prefix codescout-companion --ignore-scripts --omit=optional`.
- Post-release facts verified 2026-11-05: `codescout-companion` 1.21.0 is installed in all four profiles (`installed_plugins.json`, cache `…/sdd-misc-plugins/codescout-companion/1.21.0`), the cached hook equals the one in `main`, and the companion README no longer says `not released` (claude-plugins `a4ce3da`; design `093c235b8`). A cold start reads the cached copy or the folder: unmeasured, but both now hold the same file.

**Part of:** [[harness-delivered-hints-slices-1-and-2-state-and-resume]]

## Closed

Archived 2026-12-14 at the operator's word. A state note of 2026-11-05 after the hardening merge, including a release made by another session and load-sensitive tests; the release has happened (companion 1.26.17 today).
