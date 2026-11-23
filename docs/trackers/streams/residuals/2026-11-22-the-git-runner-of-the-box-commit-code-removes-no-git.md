---
kind: entry
status: done
title: The git runner of the box commit code removes no GIT_ variable that redirects git
closed: 2026-11-23
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
- '2026-11-23 open -> done codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-23
---

**Open.** `Git::run` in `src/cli/boxes/commit.rs` (line 58) builds `git -C <root> <args>` and removes no variable of `GIT_REDIRECTING_ENV` (`src/util/git_env.rs`) in production: its `unset` list is empty outside the tests. A command run from a hook (which exports `GIT_INDEX_FILE`) or from a submodule (`GIT_DIR`) makes `git -C <root>` act on another index or repository than the box's. `src/cli/boxes/open.rs` (around line 243) already removes all six names of the list. The lib test `add_commits_the_new_entry_when_the_readme_says_commit_new_entries_and_only_then` (`src/cli/boxes/write.rs`) inherits these variables for the same reason.

What would close it: remove every name of `GIT_REDIRECTING_ENV` in `Git::run`, as `open.rs` does, and add a test that runs `add` with `GIT_INDEX_FILE` set to another path and sees the commit land in the box's repository.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.

## Closed

`Git::command` (`src/cli/boxes/commit.rs`) now removes every name of `GIT_REDIRECTING_ENV` before it applies a test's `set` and the `index` of a step. A test inspects the one builder, as `open::git_command` does, so it does not touch the process environment (`the_git_command_removes_the_variables_that_redirect_git_and_keeps_the_index_of_a_step`). The test the entry named, which runs `add` with a junk `GIT_INDEX_FILE`, was not written: it would set the process environment, which `open.rs` records as global and racy.

- **SHA:** c7ed6a3a0 (experiments)
- **patch-id:** e741889554ba02e617a3ca39315734b395dd84e7
