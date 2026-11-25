---
kind: entry
status: done
title: Door rows exist only in builds that contain the door, and the shared release build can carry a peer's uncommitted Rust
closed: 2026-11-20
created: 2026-11-19
direction: box
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-20 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: scripts/rb.sh
status_since: 2026-11-20
---

**What is open.** The door writes `call:doc` rows only in a binary built from `experiments` at `455ec3f7c` or later. The installed binary (`~/.cache/codescout/self-bin/.../codescout`, a symlink to `target/release/codescout` of the main checkout) was built before; until someone runs `./scripts/rb.sh` and `/mcp`, no real door call writes a row and `measure-usage` sees none. `rb.sh` builds the working tree of the shared checkout, and the script's own header says it does not check for uncommitted Rust: on 2026-11-19 the tree held a peer's uncommitted edit of `src/tools/core/types.rs`, so the session that landed the door did not run it and checked the landed tip in a scratch worktree instead (live row `373523|call:doc|success|...`).

**What would close it.** A rebuild of the shared binary from a tree whose Rust is committed (or from a clean worktree of `experiments`, copying the binary to the installed path), then `/mcp` in each session that should write door rows; and, if this recurs, a check in `scripts/rb.sh` that refuses or warns when `git status --short src crates Cargo.toml Cargo.lock` is not empty.
