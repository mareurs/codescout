---
kind: entry
status: open
title: 'What still writes to the SSD of the desktop after TMPDIR moved to tmpfs: old sessions, Langfuse, Qdrant, rust-analyzer'
created: 2026-12-29
direction: box
entry_kind: residual
log:
- '2026-12-29 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
source: SSD writes, session e8ce5bac (2026-12-29)
status_since: 2026-12-29
---

**What:** on the desktop 57 GB went to the SSD in 15 minutes on 2026-12-29 (10:00 to 10:15): 1 GB was swap, 34 GB came from `user.slice`, 2.2 GB from `system.slice`. The rest is in no child cgroup (kernel threads such as the btrfs workers are there).

**Found and changed the same day (operator approved):** `TMPDIR` of the agent sessions was `~/.cache/cc-tmp` on the SSD, and now is the tmpfs `/tmp`: in `env` of `settings.json` of five Claude Code profiles, and for the service that hosts the agent terminals with a local systemd drop-in. `CLAUDE_CODE_TMPDIR` stays on disk. One whole test suite of another repository wrote 31 MB to the SSD instead of 1920 MB.

**Open:**
- Sessions and the codex app server that started before the change keep the old folder until they are restarted.
- Containers in those 15 minutes: ClickHouse of Langfuse 842 MB, `codescout-qdrant` 773 MB, MinIO of Langfuse 327 MB. The cause was not looked for.
- `rust-analyzer` wrote 1.3 GB in 100 s with its `cargo check` in this checkout: its target folder is on the SSD, outside the RAM tier.

**Method:** `io.stat` per cgroup and `/proc/<pid>/io` before and after. `write_bytes` of a process holds the writes of its ended children, so a codescout server shows the writes of the commands it ran (its own live threads: 7 of 5977 MB in 90 s).

**Done when:** a 15-minute sample after the restart of the old sessions is in this entry, and each of the last two points is fixed or accepted.
