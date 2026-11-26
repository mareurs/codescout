---
kind: entry
status: inbox
title: Each box edit call takes about 7 seconds because it refreshes the derived index, so five corrections to filed entries cost about 35 seconds
tags:
- box
- latency
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-11-26
tool: box edit
---

**What happened:** Five consecutive `codescout box quality/frictions edit <entry> --old ... --new ...` calls ran in one shell command. The log shows one `derived index refreshed` line per call with refresh_ms of 6,293, 6,037, 6,402 and 6,434, and each call also loaded the 11 classifier rules from librarian.toml again.

**Why it matters:** a session that corrects its own notes after new measurements (the normal case) pays this per edit. `edit` has no batch form, so an agent either accepts the wait or rewrites a whole section in one call.

**Measured 2026-11-26 21:00 UTC (HEAD 40f444b61, shared checkout with 297 dirty paths):** two consecutive body edits of one entry. The first took 0.42 s and logged no refresh. The second took 4.62 s and logged `derived index refreshed refresh_ms=4199 … work: Incremental { reread: 272 }`. `git status --porcelain | grep -ci '\.md$'` prints 272: the refresh rereads every dirty `.md` path of the working-tree layer (`src/librarian/derived/changes.rs`, "every `.md` path … on either side"), not the one file that changed. So the cost scales with the number of dirty Markdown files in the checkout, not with the size of the edit; a clean checkout would pay little. A refresh after a body-only edit is needed (the working-tree layer changed), but it need not reread unchanged dirty files. Corpus: one session, one checkout, two calls; the 6 s figures of the first report are the same order. Not measured: a clean checkout, or the effect of a per-path stamp.

**Unverified (rest):** whether the reread is the whole cost (parse and resolve are not timed apart).

**Worth keeping:** skip the index refresh when only a body changes, or accept several --old/--new pairs in one call.

## Evidence (auto)

- row 468704 · read_file · il1_read_overlaps_symbol · 2026-11-26 14:46:59.984 · source range overlaps named symbol(s): 'loaded_skills', 'scan_from_event' — hint: Use symbols(name='loaded_skills', include_body=true) to read the body directly. Pass force=true to read the raw line r
