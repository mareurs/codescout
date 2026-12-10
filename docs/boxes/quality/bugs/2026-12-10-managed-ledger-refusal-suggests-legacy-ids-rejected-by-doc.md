---
kind: entry
status: fixed
title: Managed-ledger refusal suggests legacy IDs rejected by doc commands
closed: 2026-12-10
created: 2026-12-10
entry_kind: bug
log:
- '2026-12-10 fixed created codescout:anonymous'
severity: low
status_since: 2026-12-10
anchors:
- src/util/librarian_guard.rs#guard_not_librarian_managed sha256:8135bbbc141d54fa1aa4defcb829dbc102c3f3ca31fca20d195160671c570f48
---

## Reproduction

Reading the managed ledger `docs/trackers/operator-rules.md` with `read_file` returned a refusal that suggested the stamped ID `fa21bfb35684794d`. `codescout call doc` returned an error for that ID, and the same get succeeded with the key `operator-rules` returned by `find`.

## Fix and verification

The refusal now gives a `codescout call doc` lookup by path and uses the returned key in the read, entry allocation and prose edit commands. The lookup includes archived ledgers. Absolute paths use the basename and the reader selects the result with the matching path.

The regression covers stamped IDs and unstamped ledgers. I followed the advertised lookup and get through the rebuilt server for a committed archive ledger in a path containing an apostrophe, using both the regular Markdown route and the absolute raw-read route.

On an active fixture, the advertised `append_entry` reserved LR-2 and the advertised `update` edited the selected section. `./scripts/gate.sh --check` passed.

## Fix provenance

- **SHA:** `d6100d5fa8bfe7061564852906a12b0ad6ee3a63`
- **patch-id:** `e9b4ea851409d8e084d66fb02e3bd70a89fc4bde`
