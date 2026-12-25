---
kind: entry
status: current
title: The author of an uncommitted edit that does not compile reads a build notice on their next tool response
anchors:
- src/agent/build_check.rs#render_notice sha256:2e6209a6667c4a410eb4f973ddab825fe8cd7d5b126bb0ad3d33cd77c3975ab0
- src/agent/build_check.rs#take_notice sha256:0245257d6eb763cfb0ad0f8c7f80b00b9dcc2dff5d3d55346f21364a795af41c
- src/server.rs#CodeScoutServer/attach_build_notice sha256:a92c9199c932a23201042ab252396f19884cba4f223333422be0d5b60d3a3f7f
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: a session whose own uncommitted Rust write reddens a checkout that other live sessions share
ships: all
status_since: 2026-12-13
---

**When:** after a codescout tool writes a `.rs` file in a checkout that another live session shares, `on_source_write` (`src/agent/build_check.rs`) starts a background `cargo check --workspace --all-targets`. When it finds an error that names a file this session wrote, `attach_build_notice` (`src/server.rs`) appends the notice to the next response, and `take_notice` (`build_check.rs`) consumes it, so one break is announced once. `CODESCOUT_NO_BUILD_CHECK=1` turns the check off. `post_process` returns early for `run_command`, so that response never carries it.
**Fed by:** `render_notice(errors)` (`build_check.rs`) over the compiler errors that name the session's own edits.
**Holds / Must not hold:** holds a statement about the reader's own working tree, not a request, and the SCOPE line: the check compiles the tree and never runs its tests, so silence is not a green gate. Its last line names the checkout (`BuildChecks::pending_notice`), because the paths are relative and the session's project can be another one. Must not be pushed to a session that did not write the file. Must not repeat after delivery.
