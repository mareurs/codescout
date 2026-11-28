---
kind: entry
status: fixed
title: file-provenance.py answers who wrote a file and says nothing about who staged it, so a reader takes the writer for the stager
closed: 2026-11-28
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:be5c3984-2bd4-45c8-897a-3b17ba6e951e'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** `bundled/file-provenance.py` prints `written by <session>` and nothing that marks the edge between authorship and staging. A reader who needs the stager of a file reads the writer line, reports it as the stager, and routes a request to a session that may hold nothing. Low severity: the output is accurate, and the gap is the missing pointer.

**Symptom:** A session ran `python3 bundled/file-provenance.py docs/trackers/architecture-boundary-session-log.md`, read `written by 9e022ef0-…`, and reported that the staged work and the in-flight edits belong to one session. The staged half was never measured. The conclusion held by luck: another session made the same substitution the same day and was wrong.

**Reproduction:** `python3 bundled/file-provenance.py <any path with staged and unstaged changes by two sessions>`. The output has lines `written by THIS session (…)` and `written by <session>`, and no line about staging.

**Root cause:** `bundled/file-provenance.py:1453` and `:1462` print only `written by`. Staging is recorded elsewhere: `scripts/post-index-change-stage-log.sh:3` ("Record WHICH SESSION staged each blob currently in the index") and `:37` ("THE STAGER WINS, NOT THE FIRST OBSERVER"), in `.git/session-stage-log` keyed on (blob, path). The two answers differ on shared checkouts: `docs/issues/archive/2026-09-16-archiving-a-peers-bug-file-refuses-both-parties-from-opposite-sides.md` measures six files authored by one session and staged by another.

**Evidence:** [[bug-fix-session-log:F-171]]. `grep -n 'written by' bundled/file-provenance.py` at lines 1453 and 1462 on 5343ff14c.

**Fix:** One line in the output of `file-provenance.py`: for who staged a path, read `.git/session-stage-log`. Not built.

**Tests added:** none.

**Resume:** Add the pointer line next to the `written by` output (`bundled/file-provenance.py:1462`) and pin it with the script's existing output test.

## Closed

Fixed in e0016b487 (patch-id f2ff2def9ee6), 444e49fbd (patch-id e7817300cc9e) on experiments: fix(provenance): restore the unlogged-path writer assertion to its own output, w. Reviewed by an Opus reviewer by reading, and the commits passed the lean and default gate lanes and clippy.
