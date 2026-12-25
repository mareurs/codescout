---
kind: entry
status: open
title: workspace=<home root> on a call is ignored while another project is the server's default
build: afac1bb72
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: high
status_since: 2026-11-17
surface: per-call workspace pin on tree, symbols, grep
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-010, reported 2026-11-17. Severity is high: the documented protection against the shared-default hazard fails in the case that needs it.

**Did:** The codescout repository was the home project and nothing else used the server. `workspace(action="activate", path="<repo>/tests/fixtures/rust-library")` (response: `read_only: true`, `languages: []`). Then, in that state:

1. `tree(path="src", workspace="<repo>", depth=1)`
2. The same with a trailing slash: `workspace="<repo>/"`
3. `symbols(path="src/tools/core/write_ack.rs", workspace="<repo>")`
4. `grep(pattern="enum WriteOutcome", workspace="<repo>", mode="files")`

Controls in the same state:

5. `tree(path="library", workspace="<repo>/tests/fixtures/python-library", depth=1)`
6. `tree(path="<repo>/src", depth=1)` (absolute `path`, no pin)
7. `tree(path="src", depth=1)` (no pin)

Then `workspace(action="activate", path="<repo>")` to restore home.

**Expected:** Per `get_guide("workspace-state")` § Per-call workspace pinning: "The pin resolves that single call against the named workspace, regardless of the server's active project."

**Got:**

```
1, 2, 7: src — 5 entries: lib.rs traits/ models/ extensions/ services/   (the fixture's tree)
3: path not found: <repo>/tests/fixtures/rust-library/src/tools/core/write_ack.rs
   Nearest existing directory: <repo>/tests/fixtures/rust-library/src
4: 0 matches
5: library — 8 entries (the Python fixture; a pin to another member WORKS)
6: src — 38 entries (the real tree; an absolute path works)
```

The pin to the workspace's own root is treated as no pin. A pin to any other registered member is honoured.

**Repro:** 1/1 sequence; calls 1 to 4 each reproduce. No other caller was active.

**Re-check 2026-11-17 (server build `325a43f86`): not reproduced.** With the `rust-library` fixture active read-only (the activation answered `languages: ["rust"]`, not `[]`), `tree(path="src", workspace=<home root>)` listed the real tree (38 entries) and `grep(pattern="enum WriteOutcome", workspace=<home root>, mode="files")` found `src/tools/core/write_ack.rs`. Without the pin the same `tree` showed the fixture's tree. So the home-root pin is honoured on this build. Whether a fix or the different activation state (`languages: []` in Albert's run) explains the difference was not established. The entry stays open.

**Cost:** The guide tells parallel callers to pin every call instead of activating. If the pin is ignored for the home root, a caller that pins to home while a peer has moved the default silently reads and writes the wrong project. With a read-only default its writes are refused (a subagent saw `doc(create)` refused as read-only in that state). It also removes the recovery path for the hazard in A-011.

**Known?** No open issue states this. Related, different symptoms: `docs/issues/archive/2026-09-28-a-pinned-write-lifts-a-read-only-activation-for-every-caller.md`, `docs/issues/archive/2026-07-10-memory-cross-embed-ignores-workspace-pin.md`, and open `docs/issues/archive/2026-10-18-a-workspace-pin-naming-a-path-that-does-not-exist-creates-a-project-there.md`. Albert did not compare them line by line.

**Idea:** Resolve a pin by canonical path against the registered roots, including the workspace root. If a pin cannot be honoured, refuse and name the root that would have been used, not a silent fallback.

## Now

**Not reproduced on 2026-12-25** (installed build of `bf4a102c7`, a fresh server over stdio, no other caller). With another project active, `tree` with the pin `<repo>`, `tree` with `<repo>/`, `symbols` and `grep` pinned to the home root all answered from the home root; the unpinned `tree` answered from the active project. Tried with three active projects: `tests/fixtures/rust-library` (language rust) and two fixture folders for which the activation named no language, the state of the report. This is the second re-check with this result. Candidate for closing.
