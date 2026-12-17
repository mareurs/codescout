---
kind: entry
status: done
title: '`box new` cannot be tried out: it refuses a scratch repository under the system temp directory and has no dry run'
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:49e636cc-40a1-4734-b0a8-38417b41be6c'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (measured 2026-11-25):** to check a new box template before I used it in claude-plugins, I made a git repository under `~/.cache/cc-tmp/...` (the session scratchpad) and ran `codescout box --project <dir> new worklog prompt-hamsa --title "Prompt audits"`. It exited with: `NOT DONE — refusing to write an artifact rooted under the system temp dir (/home/marius/.cache/cc-tmp) into the shared persistent catalog — this is how probe/test runs pollute the catalog`. The guard is right. But it leaves no way to test a template: a repository outside the temp directory writes into the shared catalog, and `box new` has no `--dry-run`.

**What I did:** I did not bypass the guard. I read the template source (`src/cli/boxes/templates/worklog/readme.md` in codescout) and ran `box new` once in the real repository, where a failure would have cost one untracked folder, and `box check` afterwards.

**Expected:** `box new --dry-run` (print the readme it would write, and the refusals), or `box check <template folder>` that validates the schema of a template without a catalog write.

## Closed

Swept 2026-12-17. The temp-dir guard was removed (68147066f). The related friction 2026-11-25-box-commands-refuse-a-repository-under-the-session is wontfix, does not reproduce. There is still no --dry-run.
