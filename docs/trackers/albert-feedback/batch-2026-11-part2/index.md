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
| [A-004](findings/A-004-index-cancel-cannot-stop-a-build-running-elsewhere.md) | 2026-11-17 | bug | low | `index(cancel)` | open | `index(action="cancel")` answers `no_active_sync` while `index(status)` reports a build `running_elsewhere`; the build keeps running |
| [A-005](findings/A-005-tree-answers-empty-directory-for-a-missing-path-a-file-and-zero-limits.md) | 2026-11-17 | bug | high | `tree` | open | `tree` answers "(empty directory)" for a missing path, a file, `max_depth=0` and `limit=0` |
| [A-006](findings/A-006-edit-code-remove-deletes-a-symbol-other-code-uses-and-answers-ok.md) | 2026-11-17 | bug | med | `edit_code` remove | open | `remove` deletes a symbol other code uses and answers `ok` with no warning (Rust and Python, broken import measured) |
| [A-007](findings/A-007-edit-code-rename-writes-any-target-name-and-python-stops-parsing.md) | 2026-11-17 | bug | high (Python) | `edit_code` rename | open | `rename` writes `class`, `1x` or an empty name; the Python file stops parsing and the symbol cannot be found again |
| [A-008](findings/A-008-rename-reports-zero-textual-matches-while-a-mention-remains.md) | 2026-11-17 | bug | med | `edit_code` rename sweep | open | `rename` reports `textual_match_count: 0` while a comment with the old name remains in a file it edited |
| [A-009](findings/A-009-edit-code-replace-rewrites-every-line-ending-of-a-crlf-file.md) | 2026-11-17 | bug | med | `edit_code` replace | open | replacing one function turns every CRLF line ending of the file into LF (10 → 0) |
| [A-010](findings/A-010-workspace-pin-on-the-home-root-is-ignored-while-another-project-is-default.md) | 2026-11-17 | bug | high | per-call `workspace` pin | open | `workspace=<home root>` is ignored while another project is the default; a pin to another member works |
| [A-011](findings/A-011-activating-a-project-with-no-detected-languages-removes-lsp-tools-for-all-callers.md) | 2026-11-17 | bug | med | `workspace(activate)` / tool list | open | activating a project with `languages: []` removes `references`, `call_graph`, `symbol_at` for every caller |
| [A-012](findings/A-012-create-file-through-an-in-project-symlink-writes-outside-the-project-without-approval.md) | 2026-11-17 | bug | med | `create_file` outside-root gate | open | a write through an in-project symlink to an unapproved directory succeeds with no approval handle |
| [A-013](findings/A-013-create-file-with-a-trailing-slash-creates-a-regular-file.md) | 2026-11-17 | bug | low | `create_file` | open | a path ending in `/` creates a regular file and echoes the slash |
| [A-014](findings/A-014-semantic-search-limit-handling-and-no-relevance-signal.md) | 2026-11-17 | bug | med | `semantic_search` | open | `limit=1000` leaks a knn error, `limit=0` returns an empty truncated list, results carry no score |
| [A-015](findings/A-015-accepted-parameters-that-are-ignored-or-read-literally.md) | 2026-11-17 | bug | med | `symbols`, `grep`, `read_file` | known (class IC-15) | invalid `kind` ignored, `limit=0` read literally, multi-line grep pattern → bare zero, wrong parameter named for a negative `start_line` |
| [A-016](findings/A-016-a-cold-language-server-reads-as-no-references.md) | 2026-11-17 | friction | med | `edit_code` rename, `references`, `call_graph` | known (family) | a language server still loading reads as "No references found" and "0 edges" |
| [A-017](findings/A-017-response-shape-and-size-ergonomics-batch.md) | 2026-11-17 | friction | low | various | open | eight small response-shape items (summary counts, status size, memory recall, error wording) |
| [A-101](findings/A-101-activate-reports-indexed-while-status-reports-behind.md) | 2026-11-16 | friction | low | `workspace(activate)` | open | `workspace(activate)` reports the index as "indexed" while `workspace(status)` says it is 6 commits behind |
| [A-102](findings/A-102-activate-says-returned-to-home-when-already-home.md) | 2026-11-16 | friction | low | `workspace(activate)` | open | `workspace(activate)` says "Returned to home project" when the project was already home |
| [A-103](findings/A-103-refresh-prompt-mandates-subagent-and-every-memory.md) | 2026-11-16 | friction | low | `onboarding(refresh_prompt)` | open | `refresh_prompt` prescribes a subagent and a read of every memory for a ~30-line file |
| [A-104](findings/A-104-outside-root-approval-for-this-session-asked-again.md) | 2026-11-16 | friction | low | outside-root write gate | open | Outside-root approval "for this session" was asked for again after re-activating the same project |
| [A-105](findings/A-105-subagent-cannot-run-any-shell-command-in-auto-mode.md) | 2026-11-16 | bug | high | companion hooks + `run_command` (subagent, auto mode) | fixed (companion 1.22.3, verified 2026-11-17) | A subagent cannot run any shell command in auto mode: Bash is routed away, and `run_command` is refused after the hook rewrites its input |

## Worked well

- Release build of afac1bb72 was clean and quick (4m17s); `codescout version` reports the exact
  SHA and `git_dirty: false`, which made it easy to prove which build was running.
- `workspace(status)` names the server's `git_sha`, pid and build id, so "which binary does this
  session use?" was answered in one call after the reconnect.
- `index(status)` shows `written_by` vs `reading_binary_sha` and `behind_commits`, which made it
  clear the index came from an older build and was 662 commits behind.
- The `LIBRARIAN_DB` override let the experimental build run on a copy of the shared catalog
  while the daily build kept using the original.
- `workspace(activate)` asks for the repo name explicitly (`repo_name_unconfirmed` with the
  suggested value, the exact call to make, and a note that it writes a committed file), so the
  agent knows to ask the user instead of writing it silently.
- `onboarding(repo_name=...)` confirmed the name, wrote one small file, and reported the checkout
  scan scope honestly ("not exhaustive: directories below the depth limit were not entered").
- After a prompt refresh, the onboarding version stamp moved only once the new prompt existed
  and the project was re-activated, and `system_prompt_stale` disappeared from the next activate.

- `edit_code(action="replace")` refuses a syntax-breaking body and an empty body, restores the file
  and says so ("left the file syntactically invalid … File restored"), with likely causes and the
  next step. (Measured 2026-11-17.)
- Refusals hand back the exact next call: a `read_file` on a ledger tracker names why and gives the
  `doc(action="get", id=…)` call; `doc(action="find", kind="bug", …)` returns a `claimable` block with
  the session id and the claim and release calls; an unknown `get_guide` topic lists the valid ones.
- A background `run_command` returns a handle at once, a wake arrives when it exits, and the hint
  explains when no wake comes and how to wait on a process it did not start.
- `grep` zero-match warnings name the filter that excluded every file (it caught two wrong globs of
  the tester's own); `symbols` and `read_file` name the nearest existing directory for a missing path.
- `create_file` over an existing file refuses and offers a replay handle that is itself refused if
  the file changed in between.
- Three parallel `edit_code` replaces on one file all applied with consistent ranges (reported by a
  subagent, not repeated by the main tester).
- Three subagents plus the main session wrote 35 lifecycle-stream entries at the same time with no lost
  or duplicate entry seen.

## Not codescout's fault

- A-003: the left-over server after `/mcp` is attributed to the harness by the existing bug file.
