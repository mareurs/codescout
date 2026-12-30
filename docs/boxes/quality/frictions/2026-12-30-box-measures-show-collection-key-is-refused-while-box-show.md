---
kind: entry
status: fixed-verified
title: box measures show <collection>/<key> is refused, while box show <collection>/<key> and box measures show <key> open the same entry
closed: 2026-12-30
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:277c7017-e194-4264-aba3-01acaa359b8c'
- '2026-12-30 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: 277c7017-e194-4264-aba3-01acaa359b8c
severity: low
status_since: 2026-12-30
tool: run_command
---

## Evidence (auto)

- row 1158670 · call:box measures/show · - · 2026-12-30 12:24:19.899 · exit code 2: no collection of box `measures` holds an entry "semantic-search/2026-12-30-markdown-chunks-with-title-headings-or-path-and-exact-vector"; name the collection: codescout box measures/box-u
- row 1156603 · call:box measures/show · - · 2026-12-30 12:20:59.434 · exit code 2: no collection of box `measures` holds an entry "semantic-search/2026-12-30-markdown-chunks-with-title-headings-or-path-and-exact-vector"; name the collection: codescout box measures/box-u

## Resolution

Fixed in `cff2d7f95`, `05c645cf2` and `5a3695945` (merged in `b6eb48ca7`); status stays `inbox` until replayed on the next installed release binary. Every entry verb now reads an entry written with its address (`<collection>/<entry>`, `<box>/<collection>/<entry>`, `<box>/<entry>`), both on a box key and on the key of one collection, and says so in a one-line note.

## Closed

Verified live on installed binary c04c5097f: codescout box measures show semantic-search/2026-12-30-markdown-chunks-with-title-headings-or-path-and-exact-vector succeeded and printed 'note: ran in measures/semantic-search: the entry is in measures/semantic-search'.
