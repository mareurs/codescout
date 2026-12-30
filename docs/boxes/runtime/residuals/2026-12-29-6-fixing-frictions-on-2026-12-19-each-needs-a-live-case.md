---
kind: entry
status: done
title: '6 fixing frictions on 2026-12-19, each needs a live case'
closed: 2026-12-30
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:cfebe4bd-4f2c-4e94-b0b9-7eb66970148f'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

13 frictions of the waves are fixed-verified (replays of 2026-12-18 and a rebuild with ./scripts/rb.sh). Six stay `fixing`:
- edit_file relative path writes to the main checkout (A3, claude-plugins main): needs a live session with cwd under .worktrees/; see the residual A3 hook not confirmed live.
- private-token refusal names the token (wave 10, d40ab601c, local only): seen once on 2026-12-19 when a flush named a token; needs a refused commit in a session.
- edit_file Nearest content, blank lines: no blank-only window in a replay, but no old binary to show the old behavior.
- worktree-remove.sh exit 3 on the session's own claude process: needs a session whose cwd is in the worktree.
- box edit sets fields on one entry per call: ruled 2026-12-19 (no bulk verb); stays fixing until the wave 7 hint shows on a double-quoted box call.
- box new reports one problem of a template folder per call: reproduced fixed earlier, no replay written in the entry.

**Promoted from:** scratch box of session b979af4a-f3a8-4f06-8bc8-df209a3f70e3, entry 2026-12-19-6-fixing-frictions-on-2026-12-19-each-needs-a-live-case (moved by the root view of session cfebe4bd-4f2c-4e94-b0b9-7eb66970148f)

## Closed

All six frictions have status fixed-verified in quality/frictions (checked 2026-12-30).
