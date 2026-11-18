# A-015 — parameters accepted and then ignored or read literally: `symbols` `kind`/`limit`, `grep` multi-line and invalid regex, `read_file` negative `start_line`

- **Kind:** bug
- **Severity:** med
- **Surface:** `symbols`, `grep`, `read_file`
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did / Got** (codescout repository, home project; one table, each call measured):

| Call | Result | Why it misleads |
|---|---|---|
| `symbols(name="Agent", kind="bogus")` | `122 matches in 47 files` | identical to `symbols(name="Agent")` (122 in 47); `kind="function"` gives 53. An invalid `kind` is dropped without a word. |
| `symbols(name="WriteOutcome", limit=0)` | `0 matches` | the symbol exists: `symbols(name="WriteOutcome")` finds it at `src/tools/core/write_ack.rs:22`. `limit=0` is read literally and the answer reads as "not found". |
| `grep(pattern="enum WriteOutcome {\n    ", path="src/tools/core/write_ack.rs", mode="content")` (a real newline in the pattern) | `0 matches`, no warning | `grep(pattern="enum WriteOutcome", …)` finds line 22. Other zero results carry a warning naming the filter; this one does not say patterns are matched per line. |
| `grep(pattern="(", …)` | header `[literal fallback]` | the regex is invalid and the tool searched the literal text; the header does not say why. Useful, but the reason is missing. |
| `read_file(path="src/tools/core/write_ack.rs", start_line=-5, end_line=10)` | `end_line provided without start_line` | the start line was provided; it is negative. The message points at the wrong parameter. |

**Expected:** an unknown `kind` is refused with the valid list (the hint already prints one elsewhere); `limit=0` is refused or means "no limit" explicitly; a pattern containing a newline gets a warning or multi-line matching; the literal fallback says "invalid regex: <reason>"; a negative `start_line` is named as invalid.

**Repro:** 5/5, measured 2026-11-17.

**Measured:** 2026-11-17: each call above, output read; the control calls for the first three are in the table.

**Root cause:** not investigated.

**Evidence:** quoted in the table.

**Cost:** each case returns something that looks like an answer. The first two can make an agent conclude a symbol does not exist.

**Known?** Same class as `docs/trackers/issue-clusters/IC-15-accepted-parameter-silently-dropped.md`; archived relative: `docs/issues/archive/2026-10-24-grep-silently-drops-native-grep-parameters-so-a-case-insensitive-search-runs-case-sensitive.md`. These specific calls are not filed.

**Idea:** one shared validator per tool: enum parameters checked against their list, integer parameters checked for range, with the tool's existing "valid values" wording in the error.
