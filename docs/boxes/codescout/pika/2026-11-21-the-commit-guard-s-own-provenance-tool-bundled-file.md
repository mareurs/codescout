---
kind: entry
status: open
title: The commit guard's own provenance tool, `bundled/file-provenance.py`, answers `UNKNOWN` with 61,000 lines of coverage gaps and treats `--help` as a path
created: 2026-11-21
entry_kind: friction
status_since: 2026-11-21
---

### U-60 — The commit guard's own provenance tool, `bundled/file-provenance.py`, answers `UNKNOWN` with 61,000 lines of coverage gaps and treats `--help` as a path

**Valid:** dated 2026-11-21

**When:** 2026-11-21, session `22ef6ed8`. A pathspec commit was refused as carrying content another session wrote. The refusal text says to identify one's own work positively with `bundled/file-provenance.py`.

**Observed:**
- `python3 bundled/file-provenance.py --help` read `--help` as a path: the first line is `UNKNOWN   --help`, then 61,006 lines, almost all `coverage gap: "Claude inherited history has an unverified native root enqueue boundary"`.
- With four real paths the first line was `UNKNOWN   scripts/gate_pool_log.py` and the output was 61,008 lines. Three gaps read `unreadable Claude history directory`.
- No verdict for any of the four files.

**Cost:** two calls, one of them a flood. The tool the guard recommends could not answer, so I fell back to file modification times against the start of my own gate run and a hunk-by-hunk read of `git diff --cached`.

**Severity:** med (the recommended step is unusable in this setup).

**Status:** partly fixed in `d63ee29ac`.

**Fixed:** `--help` and `-h` print `USAGE` and an `OPTIONS` block (`--since`, `--all`, `--context`) and exit 0 before any scan. Repeated coverage gaps print once per reason with `(N occurrences)`. Measured on the real machine after the change: one path gave 139,051 output lines before (the history had grown since the 61,008 above) and 19 after, with 14 distinct reasons. The exit code and the verdict are unchanged. Red tests `test_a_help_flag_prints_the_usage_and_scans_nothing` and `test_a_coverage_gap_that_repeats_is_printed_once_with_its_count`; guard `test_a_coverage_gap_that_occurs_once_keeps_its_plain_line`.

**Still open:** the verdict on this machine is still `UNKNOWN` for every path. The tool names the cause itself: `Claude inherited history has an unverified native root enqueue boundary` (40,445 of the gap occurrences) and `unreadable Claude history directory` (3). Not verified: why those directories are unreadable here, or whether the tool answers in another profile. The commit-guard refusal still sends the reader to a tool that cannot answer on this machine.
