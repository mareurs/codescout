---
id: a6cb5a7508b2d5c4
kind: bug
status: open
title: 'BUG: parameters accepted and then ignored or read literally: symbols kind and limit, grep multi-line and invalid regex, read_file negative start_line'
owners:
- marius
tags:
- cluster/accepted-parameter-silently-dropped
- albert-feedback
- symbols
- grep
- read_file
opened: 2026-11-17
severity: medium
---

# BUG: parameters accepted and then ignored or read literally: symbols kind and limit, grep multi-line and invalid regex, read_file negative start_line

## Summary

Five calls return something that looks like an answer while the request was invalid or was read in an unexpected way. The first two can make an agent conclude that a symbol does not exist. Reported by Albert (finding A-015, batch `albert-feedback-2026-11-part2`), who filed it as known in class `accepted-parameter-silently-dropped`; the specific calls were not filed.

## Class fit

An unknown `kind` is accepted and dropped, so the result is the unfiltered result. That is the trait of this class (a parameter accepted, then silently dropped). The other four calls share it in part: a zero `limit` is read literally, and a newline in a pattern is matched per line without a word.

## Symptom (Effect)

Build `325a43f86`, 2026-11-17, codescout repository:

| Call | Result |
|---|---|
| `symbols(name="Agent", kind="bogus")` | `122 matches in 47 files`, the same as `symbols(name="Agent")`; `kind="function"` gives 53 |
| `symbols(name="WriteOutcome", limit=0)` | `0 matches`, although the symbol exists at `src/tools/core/write_ack.rs:22` |
| `grep(pattern="enum WriteOutcome {\n    ", path="src/tools/core/write_ack.rs", mode="content")` (a real newline) | `0 matches`, no warning |
| `grep(pattern="(", path="src/tools/core/write_ack.rs", limit=2)` | header `[literal fallback]`, no reason (the regex is invalid) |
| `read_file(path="src/tools/core/write_ack.rs", start_line=-5, end_line=10)` | `end_line provided without start_line` (the start line was provided; it is negative) |

## Reproduction

5/5 on `325a43f86` (the `limit=0` case in the first batch of the re-check on the same day). Albert: 5/5 on `afac1bb72`.

## Environment

Linux, Claude Code, server build `325a43f86` (8 commits behind HEAD `331d23d45`).

## Root cause

Not investigated.

## Evidence

- The calls above, 2026-11-17.
- Class file: `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`. Archived relative: `docs/issues/archive/2026-10-24-grep-silently-drops-native-grep-parameters-so-a-case-insensitive-search-runs-case-sensitive.md`. Zero results also fall under `docs/adrs/2026-08-27-negative-results-name-their-scope.md`.

## Hypotheses tried

None.

## Workarounds

Check `kind` against the valid list; never pass `limit=0`; use single-line patterns; read the exact parameter name in an error message with care.

## Resume

One shared validator per tool: enum parameters checked against their list, integer parameters checked for range, with the tool's existing "valid values" wording in the error. A pattern with a newline gets a warning or multi-line matching. The literal fallback says "invalid regex: <reason>". A negative `start_line` is named as invalid.

## References

- Ledger entry `2026-11-17-parameters-accepted-and-then-ignored-or-read-literally` in `docs/trackers/ledgers/albert-feedback/`.
