---
kind: entry
status: fixed-verified
title: Each box edit call takes about 7 seconds because it refreshes the derived index, so five corrections to filed entries cost about 35 seconds
tags:
- box
- latency
closed: 2026-11-28
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-11-28 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-11-28
tool: box edit
---

**What happened:** Five consecutive `codescout box quality/frictions edit <entry> --old ... --new ...` calls ran in one shell command. The log shows one `derived index refreshed` line per call with refresh_ms of 6,293, 6,037, 6,402 and 6,434, and each call also loaded the 11 classifier rules from librarian.toml again.

**Why it matters:** a session that corrects its own notes after new measurements (the normal case) pays this per edit. `edit` has no batch form, so an agent either accepts the wait or rewrites a whole section in one call.

**Measured 2026-11-26 21:00 UTC (HEAD 40f444b61, shared checkout with 297 dirty paths):** two consecutive body edits of one entry. The first took 0.42 s and logged no refresh. The second took 4.62 s and logged `derived index refreshed refresh_ms=4199 … work: Incremental { reread: 272 }`. `git status --porcelain | grep -ci '\.md$'` prints 272: the refresh rereads every dirty `.md` path of the working-tree layer (`src/librarian/derived/changes.rs`, "every `.md` path … on either side"), not the one file that changed. So the cost scales with the number of dirty Markdown files in the checkout, not with the size of the edit; a clean checkout would pay little. A refresh after a body-only edit is needed (the working-tree layer changed), but it need not reread unchanged dirty files. Corpus: one session, one checkout, two calls; the 6 s figures of the first report are the same order. Not measured: a clean checkout, or the effect of a per-path stamp.

**Unverified (rest):** whether the reread is the whole cost (parse and resolve are not timed apart).

**Worth keeping:** skip the index refresh when only a body changes, or accept several --old/--new pairs in one call.

## Evidence (auto)

- row 468704 · read_file · il1_read_overlaps_symbol · 2026-11-26 14:46:59.984 · source range overlaps named symbol(s): 'loaded_skills', 'scan_from_event' — hint: Use symbols(name='loaded_skills', include_body=true) to read the body directly. Pass force=true to read the raw line r

## Closed

Fixed in 102bf0ffa (patch-id 0407de3c8058cdd831cdd682932a759d6d7f47bb). The cause was the one the entry's measurement named: the refresh plan put every path of the stored and of the new working-tree layer into the reread set, so each call reread every dirty `.md` file of the checkout even when none had changed since the last call.

Measured in isolation, on a clone of this repository with a private HOME and catalog, before the fix (release binary on PATH): 1 dirty file 87 ms, 61 dirty files 1.09 s, 281 dirty files 4.7 s; the same state again cost the same, so the cost is about 17 ms per dirty file on every call (`reread: 281`).

Fix (`src/librarian/derived/changes.rs`, `plan`): a layer path that holds the same row in the stored and the new layer (same state, same sha256 of bytes that were read) is left out of the reread set. A path that the tree diff names is still read (the first rule), and a row with no hash is always read. After the fix, same clone and same 281 dirty files, new binary (a debug build, so slower than the release one): `reread: 1`, refresh 0.37 s (first call after the binary change 1.5 s), whole call 1.45 s against 4.9 s. One more dirty file: `reread: 2`.

Tests: `a_dirty_file_whose_layer_row_did_not_change_is_not_read_again` (red first: `reread: 2` where 0 was expected) covers a second refresh with nothing changed (0), one edit (1), a revert (1) and a commit that changes the committed text of a dirty file (1), and each time compares the dump with a fresh index (E4b1-R3). Mutants that fail it: a hash comparison left out, and the tree-diff paths left out. The 375 tests of `librarian::derived`, which include the random-edit-sequence property test, pass, and the full gate is green (FMT, CLIPPY, LEAN, DEFAULT all 0).

Limits: the refresh still reads and hashes every dirty file to build the layer (`read_layer`) and runs `git status`, so a call is not free in a checkout with hundreds of dirty files: the remaining 0.37 s in a debug build was not split further. The entry's other idea (several --old/--new pairs in one `edit`) was not done. A release build was not measured after the fix, and the real shared checkout was not timed with the new binary; the clone had 281 dirty `.md` files, the shared checkout about 300. The heavy Python suites, server-stack and local-embed are outside the gate.
