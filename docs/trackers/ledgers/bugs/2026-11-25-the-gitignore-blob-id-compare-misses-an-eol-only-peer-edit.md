---
kind: entry
status: fixed
title: The gitignore blob-id compare misses an eol-only peer edit when the committed blob holds CRLF
anchors:
- src/cli/boxes/files.rs sha256:fa5290fb31edc60bbbe97c977f9ee5d789f229c2d9a4a78a0f65e2fe538165d2
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
`gitignore_has_other_changes` (`src/cli/boxes/files.rs`, fix e032f9229) hashes both sides with `git hash-object --path`, which always turns CRLF into LF. When the committed `.gitignore` blob already holds CRLF under an auto eol mode (`core.autocrlf=true|input`, `text=auto`), a peer's eol-only edit (`target/\n.hidden/\n`) gets the same id, so no warning prints, but `git add` would store a different blob. The old byte compare warned here. Very narrow; the warning is advisory.

## Reproduction
Scratch repo: commit `target/\r\n`, set `core.autocrlf=true`, rewrite the working file as `target/\n.hidden/\n`. `git diff HEAD --numstat` says `2 1`; both blob ids are 309832f2.

## Fix
When the committed blob contains `\r`, compare raw bytes as before, or add `--no-filters` in that case. Test: the CRLF-blob case with an eol-only edit expects the warning.

## Also
`wait_with_output()?` returns before `f.join()`, so the feeder thread is left unjoined; use `std::thread::scope` like `refuse_ignored`. No test covers the `_ => true` arm (a git failure falls back to a warning).

## Resume
Write the CRLF-blob test first.

## Fix provenance

- **SHA:** `7f260142e52c435f18511948436815dabaa64d25` (`experiments`)
- **patch-id:** `f7c827b5c19f76a0edf9b644eb76c55f845192b5`

## Closed

An eol-only edit of a committed CRLF .gitignore now warns: a blob holding CR is compared by raw bytes. The feeder thread is joined in a scope; the git-failure fallback has a test. Fixed in 7f260142e.
