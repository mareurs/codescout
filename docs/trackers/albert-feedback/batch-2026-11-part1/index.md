# codescout experiments-albert — field feedback

Purpose: findings from using codescout branch `experiments-albert` (build `afac1bb72`) on real
work, for the maintainer.

## Rules

- One file per finding: `findings/A-NNN-<slug>.md` from `findings/_TEMPLATE.md`; numbers are
  never reused. Every finding gets a row in the Index below.
- Kind: bug, friction, doc-drift, perf, win. Severity: low, med, high (high = data loss, a wrong
  result shown as right, or work blocked). Status: open or known.
- Before filing, search the repo's `docs/issues/` (status open, taken, investigating) and
  `docs/trackers/frictions/`. If already filed: Status `known`, cite the file.
- Scrub everything: no absolute paths (write `<project>/...`), no client or third-party names,
  no secrets, no source of private projects.
- Privacy (strict): no names of the user's own projects, clients or collaborators (say
  "a private project"); no usernames, hostnames, emails, tokens, API keys, URLs of private
  services or local ports; no file contents, prompts or output taken from private projects;
  nothing from personal notes, profiles or learning trackers. A finding describes codescout's
  behaviour only, reproduced on generic examples where possible.
- Before sending: run a scan for paths, names and secret patterns over every file except
  `raw/`, and the user reviews the full list of files and their contents before the zip
  leaves this machine.
- `raw/` holds transcripts and logs and is not sent unless asked.
- To send: zip this folder without `raw/`.

## Index

| ID | Date | Kind | Severity | Surface | Status | Title |
|---|---|---|---|---|---|---|
| [A-001](findings/A-001-session-bridge-text-gaps.md) | 2026-11-16 | doc-drift | med | session-bridge plugin docs/skill | open | session-bridge text leaves the receiver, the backup's preconditions and the timing rules unclear |
| [A-002](findings/A-002-incremental-index-build-gives-no-remaining-work.md) | 2026-11-16 | friction | low | index build/status | known (partly) | An incremental index build gives no sense of how much work is left |
| [A-003](findings/A-003-mcp-reconnect-leaves-old-server-running.md) | 2026-11-16 | bug | low | `/mcp` reconnect | known | `/mcp` reconnect left the replaced server running (still reproduces on 2.1.325) |

## Worked well

- Release build of afac1bb72 was clean and quick (4m17s); `codescout version` reports the exact
  SHA and `git_dirty: false`, which made it easy to prove which build was running.
- `workspace(status)` names the server's `git_sha`, pid and build id, so "which binary does this
  session use?" was answered in one call after the reconnect.
- `index(status)` shows `written_by` vs `reading_binary_sha` and `behind_commits`, which made it
  clear the index came from an older build and was 662 commits behind.
- The `LIBRARIAN_DB` override let the experimental build run on a copy of the shared catalog
  while the daily build kept using the original.

## Not codescout's fault

- A-003: the left-over server after `/mcp` is attributed to the harness by the existing bug file.
