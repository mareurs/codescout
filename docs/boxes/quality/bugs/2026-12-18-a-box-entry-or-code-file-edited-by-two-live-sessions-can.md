---
kind: entry
status: open
title: A box entry or code file edited by two live sessions can still carry a peer's uncommitted edits into one pathspec commit
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:9d56d5a3-7ff3-49d2-aed8-b677b149a1e1'
severity: low
status_since: 2026-12-18
---

**Summary:** The capture of [[2026-11-24-a-commit-of-a-shared-tracker-file-carries-another-session-s]] no longer shows on flat trackers since entries became one file each (W49 on), but its mechanism is unchanged: `git add <path>` then `git commit -- <path>` takes every live edit of that path, and the two guards pass. The paths left exposed are box entries and code files that two sessions edit in one hour.

**Evidence (measured 2026-12-18, `files/2026-12-18-bl-95-commit-of-a-shared-tracker-file-carries-a-peer-s-edits/exposure.py` of runtime/open-issue-work-queue):** pairs of commits of one file by two sessions within 60 minutes: box entries 19 (W50) and 14 (W51); code 43 (W51). Most box-entry pairs read as hand-offs (file, then triage or fix). Not measured: how many held uncommitted peer content; that needs the transcripts.

**Fix candidates:** a cheap commit-time signal without transcripts. For a box entry, the frontmatter `log:` lines carry the writing session for a status change (`codescout:<session>`), so a staged diff that adds a log line of another session than the commit's Session-Id can be named in an advisory; body edits by `--old/--new` add no log line, so this covers only status changes. For code, no cheap signal is known.

**Resume:** first measure how many of the W50-W51 pairs were captures (one transcript check per pair, by `bundled/file-provenance.py` on the pair's path), then decide whether the advisory is worth building.
