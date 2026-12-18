---
kind: entry
status: mitigated
title: A commit of a shared tracker file carries another session's uncommitted edits to it, and no pre-commit check names the file's other writers
closed: 2026-12-18
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:be5c3984-2bd4-45c8-897a-3b17ba6e951e'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-18 open -> mitigated codescout:9d56d5a3-7ff3-49d2-aed8-b677b149a1e1'
severity: med
status_since: 2026-12-18
---

**Summary:** A session that commits a shared file by path commits every other session's uncommitted edits to that file as well. Both pre-commit guards pass, so the commit holds peer work and its message names none of it. Every session that appends to a tracker on a shared checkout is exposed.

**Symptom:** Entries `F-125` and `W-117`, written to `docs/trackers/archive/bug-fix-session-log.md` by one session and left uncommitted, arrived in commit `4a2ee82d` ("test(attribute-red): a secondary span into a CLEAN file must yield no author"). The message names neither entry. `git log -S'F-125' -- docs/trackers/archive/bug-fix-session-log.md` returns `4a2ee82d`, and the file no longer appeared in `git status --short`.

**Reproduction:** On a checkout shared by two sessions (`git rev-parse --short HEAD` at filing: 5343ff14c):
1. Session A appends a section to a tracker file and leaves it uncommitted.
2. Session B edits the same file, runs `git add <file>`, then `git commit -F <msg> -- <file>`.
3. B's commit holds A's section, and `git status --short` no longer lists the file.

**Root cause:** `git add <path>` stages the whole current content of the path. The two guards do not look at who else wrote the file: "refuse a pathspec commit carrying unstaged content" passes because B's own `add` staged everything, and "refuse an index commit carrying another session's staged paths" (`scripts/pre-commit-foreign-index.sh`) passes because the commit is a pathspec commit and the path is B's own. `grep -l -i provenance scripts/pre-commit-*.sh` finds no file (exit 1): `bundled/file-provenance.py` is not consulted at commit time.

**Evidence:** [[bug-fix-session-log:F-130]]. The capturing session recorded the same event as Instance 10 in `docs/boxes/quality/bugs/2026-12-01-a-peer-session-s-commit-captured-this-session-s-in-flight.md`. Attribution by trailer: `git log -1 --format='%(trailers:key=Session-Id,valueonly)' 4a2ee82d`.

**Fix:** A pre-commit advisory, not a refusal, that names staged files whose last writer per `bundled/file-provenance.py` is another session. Not built. The parent file lists it under Candidate remedies.

**Measured 2026-12-17 on 0fb7ddf6d:** `python3 bundled/file-provenance.py <one path>` takes 32 s wall time (27 s user) and answers UNKNOWN for a file with no recorded write, because the scan reads the transcripts of every profile. A pre-commit advisory that calls it on every commit costs that on each commit, so the Fix above is not viable as written. A viable route needs a cached or incremental provenance index, or a cheap commit-time signal that does not read transcripts. Not built, not prototyped.

**Tests added:** none.

**Resume:** Read Candidate remedies in the parent file, then prototype the advisory in `scripts/pre-commit-run.sh` on top of `bundled/file-provenance.py`.

## Closed

Mitigated by the move to one file per box entry (operator, 2026-12-18): same-file commit pairs of two sessions within 60 min on docs/trackers/ went 21 (W47), 28 (W48), then 0 in every week from W49 (measured by files/2026-12-18-bl-95-commit-of-a-shared-tracker-file-carries-a-peer-s-edits/exposure.py of runtime/open-issue-work-queue). The mechanism stays for box entries and code: [[2026-12-18-a-box-entry-or-code-file-edited-by-two-live-sessions-can]].
