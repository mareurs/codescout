---
kind: entry
status: promoted
title: 'Optimistic concurrency for codescout writes: reads return a version, writes may name it, a stale write is refused'
closed: 2026-12-13
created: 2026-12-13
entry_kind: idea
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> promoted codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
source: operator, 2026-12-13, from context-engineering/claude-patterns
status_since: 2026-12-13
when: next
---

**Valid:** dated 2026-12-13

**Rests on:** [[2026-12-13-a-write-names-the-version-it-read-and-a-stale-write-is]] and [[2026-12-13-a-parameter-that-states-what-the-agent-believes-the-state-is]] (the Claude patterns, validated by the operator on 2026-12-13), [[shared-checkout-commit-sequence]].

## Idea

A read returns the version of what it read. A write may name that version, or the target it believes it acts on. The server refuses a write whose version is no longer live, and the refusal names the live version, so the agent re-reads and redoes the change instead of resending it. This is optimistic concurrency, as in `base_version` of claude-artifacts and `ifVersion` of its `db_write`. A declared belief such as `artifact_title` of `delete_artifact` is the same contract at a coarser grain, so it is one idea, not two.

## What exists today

Checked 2026-12-13 at `experiments` `b0afdaa2a`:

- A grep of `src/**/*.rs` for `if_version|expected_sha|base_sha|base_version|expect_hash|if_match` found 0 matches.
- `edit_file` and `codescout box <key> edit --old/--new` anchor on a text that must occur once, not on a version.
- `codescout box` reports a conflict after it happens: "stuck: …: the working file changed after its last record".
- The shared-index hook refuses a commit that carries another session's staged path. It guards the commit, not the write.
- A session-local read tracker exists for markdown: `SectionCoverage` (`src/tools/section_coverage.rs`) records which sections a session read and the file's mtime, and every markdown write updates the mtime (`src/tools/edit_file/mod.rs:1160-1163`). `edit_markdown` returns an advisory hint for unread sections after the write (`src/tools/markdown/edit_markdown.rs:198-206`). It does not refuse, it sees one session only, and it covers markdown only. The same hint on `edit_file` was removed: "telemetry showed it never fired across ~1.7k edit_file calls" (`src/tools/edit_file/mod.rs:1332-1334`). The name grep above missed this; it was found by searching for the behaviour.

## What is missing

- A version in the answer of the reads that precede a write: `box show`, `memory read`, `read_file`.
- An optional parameter on the writes (`edit_file`, `edit_code`, `box edit`, `memory edit`) that the server checks, and a refusal that names the live version.
- A decision on what a version is: a content hash (no store needed) or a counter.

## Costs

- IRON LAW 4, token economy: every read that can precede a write carries a version.
- IRON LAW 1, simplicity: a new optional parameter on several writes. Absent, today's behaviour stays, so the IRON LAW 6 leniency holds.

## What would show it wrong

No measurement yet of how often two sessions write the same file or entry between one's read and its write. If that never happens on this checkout, the bytes are not worth it.

## Closed

**Promoted to:** docs/trackers/capability-proposals.md, CAP-17
