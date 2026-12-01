---
kind: entry
status: known
title: 'Parameters accepted and then ignored or read literally: symbols kind and limit, grep multi-line and invalid regex, read_file negative start_line'
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 known created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: med
status_since: 2026-11-17
surface: symbols, grep, read_file
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-015, reported 2026-11-17. Albert filed it as `known` (class [[ic-15-accepted-parameter-silently-dropped:IC-15]]); the specific calls are not filed elsewhere.

**Did / Got** (codescout repository, home project; each call measured):

| Call | Result | Why it misleads |
|---|---|---|
| `symbols(name="Agent", kind="bogus")` | `122 matches in 47 files` | Identical to `symbols(name="Agent")` (122 in 47); `kind="function"` gives 53. An invalid `kind` is dropped without a word. |
| `symbols(name="WriteOutcome", limit=0)` | `0 matches` | The symbol exists: `symbols(name="WriteOutcome")` finds it at `src/tools/core/write_ack.rs:22`. `limit=0` is read literally and the answer reads as "not found". |
| `grep(pattern="enum WriteOutcome {\n    ", path="src/tools/core/write_ack.rs", mode="content")` (a real newline in the pattern) | `0 matches`, no warning | `grep(pattern="enum WriteOutcome", …)` finds line 22. Other zero results carry a warning that names the filter; this one does not say that patterns are matched per line. |
| `grep(pattern="(", …)` | header `[literal fallback]` | The regex is invalid and the tool searched the literal text. The header does not say why. |
| `read_file(path="src/tools/core/write_ack.rs", start_line=-5, end_line=10)` | `end_line provided without start_line` | The start line was provided; it is negative. The message points at the wrong parameter. |

**Expected:** An unknown `kind` is refused with the valid list. `limit=0` is refused or means "no limit" explicitly. A pattern that contains a newline gets a warning or multi-line matching. The literal fallback says "invalid regex: <reason>". A negative `start_line` is named as invalid.

**Repro:** 5/5.

**Re-checked on the current build (2026-11-17, this session):** `symbols(name="WriteOutcome", limit=0)` still answers `0 matches`. The other four were not re-run.

**Re-check 2026-11-17 (server build `325a43f86`):** all five calls reproduce (`kind="bogus"` gives 122 matches as without `kind`; `limit=0` gives `0 matches`; the multi-line grep pattern gives `0 matches` with no warning; `grep(pattern="(")` shows `[literal fallback]` with no reason; a negative `start_line` is reported as `end_line provided without start_line`). The specific calls are now filed as `docs/issues/archive/2026-11-17-accepted-parameters-that-are-ignored-or-read-literally-in-symbols-grep-and-read-file.md`.

**Fixed:** 2026-11-17 at `7eab3a15d` (patch-id `f9c0fb70b38f`) for four of the five calls: `symbols` refuses an unknown `kind` and `limit=0`, `grep` refuses a newline in the pattern, and the `grep` compact header says why a pattern fell back to literal text. NOT changed: `read_file` with a negative `start_line`, which is read as absent on purpose and pinned by a test. The issue file is `fixed` with that caveat in its `unverified` field. The entry stays `known` because one call is open.

**Verified live:** 2026-11-17 on server build `60382d8d6`: unknown `kind`, `limit=0`, newline in a `grep` pattern and the literal-fallback header all behave as described in the Fixed paragraph.

**Cost:** Each case returns something that looks like an answer. The first two can make an agent conclude that a symbol does not exist.

**Known?** Same class as `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`. Archived relative: `docs/issues/archive/2026-10-24-grep-silently-drops-native-grep-parameters-so-a-case-insensitive-search-runs-case-sensitive.md`. The zero results also fall under `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`. These specific calls are not filed.

**Idea:** One shared validator per tool: enum parameters checked against their list, integer parameters checked for range, with the tool's existing "valid values" wording in the error.
