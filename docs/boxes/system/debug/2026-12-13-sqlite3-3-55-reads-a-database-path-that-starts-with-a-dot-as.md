---
kind: entry
status: current
title: sqlite3 3.55 reads a database path that starts with a dot as a dot-command; write ./.codescout/usage.db
blind_spot: Only 3.55.0 was tried; the first version that reads a leading-dot path as a dot-command is not known.
created: 2026-12-13
entry_kind: pitfall
log:
- '2026-12-13 current created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
needs: sqlite3 3.55.0 (2026-12-07) or the version that changed this; seen with that version only
question: Why does sqlite3 -readonly .codescout/usage.db fail with unknown command?
run: sqlite3 -readonly ./.codescout/usage.db "<query>"
source: session 38ed83f7, 2026-12-13
status_since: 2026-12-13
verified_at: 2026-12-13, sqlite3 3.55.0 on this machine, called from Python without a shell
---

**Wrong form:** `sqlite3 -readonly .codescout/usage.db "select 1"` (with or without `-readonly`) exits 1:

```
Error: unknown command or invalid arguments:  "codescout/usage.db". Enter ".help" for help
```

sqlite3 3.55.0 takes the path, which starts with `.`, for the dot-command `.codescout/usage.db`, so the query never runs on the database.

**Right form:** `sqlite3 -readonly ./.codescout/usage.db "select 1"` prints `1`. In Python, `sqlite3.connect("file:.codescout/usage.db?mode=ro", uri=True)` is not affected.

**What showed it:** the same three argument lists run from Python with `subprocess.run(["sqlite3", ...])`, no shell in between: `-readonly .codescout/usage.db` exits 1, `.codescout/usage.db` exits 1, `-readonly ./.codescout/usage.db` exits 0. So the shell and the codescout runner are not the cause.

**Where the wrong form is written:** `docs/PROBES.md`, the recipe [[2026-11-22-usage-db-sql-recipes-corpus-size-call-mix-latency-share]], `docs/trackers/frictions/statistics.md:589` and about 25 other lines (`git grep -n "sqlite3 -readonly \.codescout"` and `git grep -n "sqlite3 \.codescout"`). Most are history; the ones a session runs from are `docs/PROBES.md` and the recipe.
