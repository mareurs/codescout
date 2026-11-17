# A-010 — `workspace=<home root>` on a call is ignored while another project is the server's default

- **Kind:** bug
- **Severity:** high (the documented protection against the shared-default hazard fails in the case that needs it)
- **Surface:** per-call `workspace` pin on `tree`, `symbols`, `grep`
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:** codescout repository as the home project, nothing else using the server. `workspace(action="activate", path="<repo>/tests/fixtures/rust-library")` (response: `read_only: true`, `languages: []`), then in that state:

1. `tree(path="src", workspace="<repo>", depth=1)`
2. the same with a trailing slash: `workspace="<repo>/"`
3. `symbols(path="src/tools/core/write_ack.rs", workspace="<repo>")`
4. `grep(pattern="enum WriteOutcome", workspace="<repo>", mode="files")`

Controls in the same state:

5. `tree(path="library", workspace="<repo>/tests/fixtures/python-library", depth=1)`
6. `tree(path="<repo>/src", depth=1)` (absolute `path`, no pin)
7. `tree(path="src", depth=1)` (no pin)

Then `workspace(action="activate", path="<repo>")` to restore home.

**Expected:** per `get_guide("workspace-state")` § Per-call workspace pinning: "The pin resolves that single call against the named workspace, regardless of the server's active project."

**Got:**

```
1, 2, 7: src — 5 entries: lib.rs traits/ models/ extensions/ services/   (the fixture's tree)
3: path not found: <repo>/tests/fixtures/rust-library/src/tools/core/write_ack.rs
   Nearest existing directory: <repo>/tests/fixtures/rust-library/src
4: 0 matches
5: library — 8 entries (the Python fixture; the pin to another member WORKS)
6: src — 38 entries (the real tree; absolute path works)
```

The pin to the workspace's own root is treated as no pin. A pin to any other registered member is honoured.

**Repro:** 1/1 sequence, calls 1–4 each reproduce, measured 2026-11-17.

**Measured:** 2026-11-17: the seven calls above, outputs read. No other caller was active.

**Root cause:** not investigated.

**Evidence:** quoted above.

**Cost:** the guide tells parallel callers to pin every call instead of activating. If the pin is ignored for the home root, a caller that pins to home while a peer has moved the default silently reads and writes the wrong project, and with a read-only default its writes are refused (a subagent saw `doc(create)` refused as read-only in that state). It also removes the recovery path for the hazard in A-011.

**Known?** No open issue states this. Related, different symptoms (archived unless marked): `2026-09-28-a-pinned-write-lifts-a-read-only-activation-for-every-caller`, `2026-07-10-memory-cross-embed-ignores-workspace-pin`, open `2026-10-18-a-workspace-pin-naming-a-path-that-does-not-exist-creates-a-project-there`. Not compared line by line.

**Idea:** resolve a pin by canonical path against the registered roots, including the workspace root; if a pin cannot be honoured, refuse with the root that would have been used instead of falling back silently.
