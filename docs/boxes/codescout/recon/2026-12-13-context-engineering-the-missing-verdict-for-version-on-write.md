---
kind: entry
status: done
title: 'context-engineering: the missing verdict for version-on-write rested on a name grep; SectionCoverage already tracks reads'
closed: 2026-12-24
created: 2026-12-13
entry_kind: friction
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the pattern [[2026-12-13-a-write-names-the-version-it-read-and-a-stale-write-is]] was set `codescout: missing` on a grep for `if_version|expected_sha|base_sha|base_version|expect_hash|if_match` (0 matches), and the horizon idea [[2026-12-13-optimistic-concurrency-for-codescout-writes-reads-return-a]] repeated it. A search for the behaviour (read before write) found `SectionCoverage` (`src/tools/section_coverage.rs`): a per-session record of the markdown sections read and the file's mtime, with an advisory unread-section hint after `edit_markdown` (`src/tools/markdown/edit_markdown.rs:198-206`). The `edit_file` twin of that hint was removed after "~1.7k edit_file calls" without a fire (`src/tools/edit_file/mod.rs:1332-1334`).

**What I did:** added both facts to the horizon idea's "What exists today" (`62cac197b`). The verdict `missing` stands for the pattern as written (a stale write refused), but the idea now starts from the tracker and from the telemetry that a read hint never fired.

**Worth keeping:** the open lesson [[2026-12-06-carbon-migration-before-deciding-to-build-a-feature-search]] covers this; it was not applied because recon ran after the verdicts, not before them.

## Closed

Its rule is now this lesson, which every scout reads.

Evidence: [[2026-12-24-before-you-write-that-codescout-lacks-something-search-for]]
