---
kind: entry
status: done
title: A door call leaves usage.db-wal and usage.db-shm beside the database, and no code was found that ignores them outside this repository
closed: 2026-11-20
created: 2026-11-19
direction: code-mode
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-20 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: src/usage/db.rs open_db_door; src/memory/mod.rs ensure_gitignored
status_since: 2026-11-20
---

**What is open.** The lean door write does not checkpoint at close (`SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE`), so after a door call `.codescout/usage.db-wal` and `.codescout/usage.db-shm` stay on disk when no other connection closes after it. Before, the server's last close removed them. This repository ignores `/.codescout/usage.db`, `-wal` and `-shm` in its `.gitignore`. The plan (R9) claimed that in another project the activation of the server writes the ignore; the only ignore writer found in the code is `MemoryStore::ensure_gitignored` (`src/memory/mod.rs:92`) for `private-memories/`, so the claim is unproven: a project that ignores only `usage.db` (or nothing) shows the two files as untracked after a door call. The door never creates `usage.db` itself (R9), so a project where the server never ran has none of the three.

**What would close it.** Find or write the code that gitignores `.codescout/usage.db*` on activation (read the onboarding and activation paths, then test in a scratch git repository: activate, run a door call, `git status`); if none exists, write the ignore for the three names where the server creates `usage.db`, or let the door checkpoint at close when it is the last connection (cost: the five fsyncs the lean write removed).
