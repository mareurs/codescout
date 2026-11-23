---
kind: entry
status: in-force
title: Machine-Wide Startup-Env Symlink Can Silently Contradict the Running docker-compose Profile
anchors:
- src/config/global.rs sha256:b507c46efa743181608cbd4a8cacc2d43767023647fe18aa7674fe3a6e7858ae
- docs/issues/archive/2026-08-23-index-build-fails-embed-batch-sparse-send.md sha256:22690e5de25bb397f6042426b14ab4fd2d3dc810da0469e22cfcd1f011aa2d11
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

- `codescout::config::load_startup_env()` (`src/config/global.rs`) never reads a repo's `.env*` files. It reads only `$CODESCOUT_ENV_FILE`, else `$XDG_CONFIG_HOME/codescout/.env` (a `$HOME`-scoped symlink shared by every codescout process on the machine).
- Symptom: `index(action="build")` fails on an embed_batch call (e.g. `embed_batch sparse send`) but the configured URL answers a direct `curl`.
- Do not assume the URL is wrong. Check `readlink -f ~/.config/codescout/.env`, and whether its `CODESCOUT_DISABLE_SPARSE` / `CODESCOUT_SPARSE_EMBEDDER_URL` match the docker-compose profile actually running (`docker ps -a`), not the repo's `.env`/`.env.gpu`/`.env.amd`.
- The symlink target can drift stale silently (e.g. pointing at a profile whose services were removed); nothing warns.
- See `docs/issues/archive/2026-08-23-index-build-fails-embed-batch-sparse-send.md` and `bug-fix-session-log:F-59`.
