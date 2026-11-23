---
id: a6cb5a7508b2d5c4
kind: bug
status: fixed
title: 'BUG: parameters accepted and then ignored or read literally: symbols kind and limit, grep multi-line and invalid regex, read_file negative start_line'
owners:
- marius
tags:
- cluster/accepted-parameter-silently-dropped
- albert-feedback
- symbols
- grep
- read_file
closed: 2026-11-17
opened: 2026-11-17
severity: medium
unverified: The read_file negative start_line call is NOT fixed. The other four are verified live. An agent that passed an unknown kind such as 'method' now gets a refusal instead of an unfiltered result.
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
- Class file: `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`. Archived relative: `docs/issues/archive/2026-10-24-grep-silently-drops-native-grep-parameters-so-a-case-insensitive-search-runs-case-sensitive.md`. Zero results also fall under `docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`.

## Hypotheses tried

None.

## Workarounds

Check `kind` against the valid list; never pass `limit=0`; use single-line patterns; read the exact parameter name in an error message with care.

## Resume

Fixed by `7eab3a15d` for four of the five calls. The fifth (`read_file` negative `start_line`) was left on purpose. See Fix.

## Fix

- `symbols` refuses an unknown `kind` (`unrecognized kind 'bogus'`, with the list in `KIND_FILTERS`, `src/symbol/query.rs`) and `limit=0` (`refuse_zero_bound`, `src/tools/core/params.rs`).
- `grep` refuses a pattern that holds a newline (it matches one line at a time, so it can never match).
- The compact `grep` header now says why: `[literal fallback] (pattern was not valid regex; searched as literal text)`.
- NOT changed: `read_file` with a negative `start_line`. `requested_line_range` (`src/tools/read_file.rs`) documents that a `start_line` that is not a non-negative integer reads as absent, and a test pins `start_line=-1` reading the whole file. Changing the message alone would need that design decision first.

## Fix provenance

- **SHA:** `7eab3a15d` (`experiments`)
- **patch-id:** `f9c0fb70b38f234191e492a3555791fbb996d24c`

The same commit fixes eight other findings of Albert's batch.

## Tests added

Four tests: `an_unknown_symbols_kind_is_refused_with_the_valid_list` and `a_zero_symbols_limit_is_refused_not_answered_as_no_match` in `src/tools/symbol/tests.rs`; `the_literal_fallback_header_says_why` and `a_pattern_holding_a_newline_is_refused_because_lines_match_one_at_a_time` in `src/tools/edit_file/tests.rs`. All four failed against the old code (measured 2026-11-17).

## Verified live

2026-11-17 on server build `60382d8d6`: `symbols(name="Agent", kind="bogus")` answers `unrecognized kind 'bogus'` with the eight valid kinds; `symbols(name="WriteOutcome", limit=0)` answers `limit must be at least 1`; `grep` with a newline in the pattern answers `the pattern holds a newline, and grep matches one line at a time`; `grep(pattern="(")` shows `[literal fallback] (pattern was not valid regex; searched as literal text)`. The `read_file` call was not changed.

## References

- Ledger entry `2026-11-17-parameters-accepted-and-then-ignored-or-read-literally` in `docs/trackers/ledgers/albert-feedback/`.
