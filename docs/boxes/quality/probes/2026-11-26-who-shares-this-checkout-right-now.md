---
kind: entry
status: live
title: Who shares this checkout right now?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- provenance
---

**Measures:** Which Claude Code sessions actually share a checkout — the **population** every cross-session authorship question is eliminating over. Walks `/run/user/$UID/cc-socks/*.sock` → `/proc/<pid>/{comm,cwd}`, marks the caller, and lists stale sockets separately

**Run:** `./scripts/peer-sessions.sh .` (this checkout) or bare (all). The script stays where it is: it is a shell script that `scripts/commit-mine.sh`, `scripts/pre-commit-foreign-index.sh` and `.github/workflows/ci.yml` run.

**Know before you run it:** **Run it before any "who else is here" or "who wrote this" reasoning** — `ListAgents` is scoped to ONE profile's registry over a machine-global socket dir, and reports its short count as complete. Measured 2026-08-30: ListAgents said **3** in this checkout, the probe found **5**, one running since 11:10:52 and invisible to every participant all day; six authorship misattributions were made that afternoon, each a correct elimination over a population short by at least two. **It bounds the population and does NOT attribute a write** — elimination over a complete set is still elimination, so ask or find a positive ID. Also: it counts Claude sessions, not codescout users (2 of the 5 ran a codescout MCP server); a stale socket's `cwd` is unknowable, so stale rows are excluded from the filtered count; and it is per-machine, so sessions elsewhere are invisible by construction. Do **not** identify the caller with `pgrep … \| head -1` — several servers run at once, and on 2026-08-30 that sampled a chain terminating at a *peer*, naming the caller as a session that sends it messages

**Row source:** [`scripts/peer-sessions.sh`](../../../../scripts/peer-sessions.sh)
