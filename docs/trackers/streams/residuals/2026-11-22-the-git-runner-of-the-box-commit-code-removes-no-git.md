---
kind: entry
status: open
title: The git runner of the box commit code removes no GIT_ variable that redirects git
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open.** `Git::run` in `src/cli/boxes/commit.rs` (line 58) builds `git -C <root> <args>` and removes no variable of `GIT_REDIRECTING_ENV` (`src/util/git_env.rs`) in production: its `unset` list is empty outside the tests. A command run from a hook (which exports `GIT_INDEX_FILE`) or from a submodule (`GIT_DIR`) makes `git -C <root>` act on another index or repository than the box's. `src/cli/boxes/open.rs` (around line 243) already removes all six names of the list. The lib test `add_commits_the_new_entry_when_the_readme_says_commit_new_entries_and_only_then` (`src/cli/boxes/write.rs`) inherits these variables for the same reason.

What would close it: remove every name of `GIT_REDIRECTING_ENV` in `Git::run`, as `open.rs` does, and add a test that runs `add` with `GIT_INDEX_FILE` set to another path and sees the commit land in the box's repository.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.
