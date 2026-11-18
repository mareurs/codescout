# codescout experiments-albert — deep smoke test report (2026-11-17)

Build `afac1bb72` (clean), branch `experiments-albert`, client Claude Code, project: the codescout repository and its throwaway fixtures under `tests/fixtures/`. The semantic index is 662 commits behind HEAD on purpose, so `semantic_search` ranks are stale; only behaviour that misleads beyond that is counted.

Files: `index.md` (index), `findings/A-005 … A-017` (one per finding, in the `_TEMPLATE.md` shape plus `Measured` and `Root cause`), `test-log.md` (scenario results).

## 1. Method

- **Main session:** direct pass over `workspace`, `symbols`, `grep`, `tree`, `read_file`, `semantic_search`, `references`, `call_graph`, `memory`, `doc`, `index`, `run_command` (including background + wake), `edit_code` (rename, remove, replace), `edit_file`, `create_file`.
- **Three subagents**, each briefed with the reporting skill (`codescout-companion:reconnaissance`, destination overridden to a lifecycle stream), the Iron Laws, the privacy rule and the list of already-reported items: `explorer` (read-only code questions, 33 calls), `adv-read` (hostile and boundary inputs on read tools, 106 calls), `adv-write` (the same on write tools, confined to one throwaway fixture, 105 calls).
- **Verification rule:** a finding is filed only if the agent that files it reproduced it on this build with the call shown. Everything the subagents saw that I did not repeat is listed in § 3 and is not filed. The duplicate check was run against `docs/issues/` (including `archive/`) and `docs/trackers/frictions/`.

## 2. Findings (all measured by the filing agent)

| ID | Severity | Surface | One line |
|---|---|---|---|
| A-005 | high | `tree` | "(empty directory)" for a missing path, a file, `max_depth=0`, `limit=0` |
| A-010 | high | per-call `workspace` pin | pin to the home root ignored while another project is default; a pin to another member works |
| A-007 | high (Python) | `edit_code` rename | `class`, `1x`, empty name written; Python stops parsing; symbol not found afterwards |
| A-006 | med | `edit_code` remove | deletes a symbol that is still used, `ok`, broken import measured |
| A-008 | med | `edit_code` rename | `textual_match_count: 0` while a comment with the old name remains in an edited file |
| A-009 | med | `edit_code` replace | CRLF file becomes all LF after a one-function replace |
| A-011 | med | `workspace(activate)` | a project with `languages: []` removes three tools for all callers |
| A-012 | med | `create_file` | write through an in-project symlink to an unapproved directory, no ack |
| A-014 | med | `semantic_search` | knn error leak for `limit=1000`, empty truncated list for `limit=0`, no score |
| A-015 | med | `symbols`, `grep`, `read_file` | accepted parameters ignored or read literally |
| A-016 | med | rename, `references`, `call_graph` | a loading language server reads as "no references" / "0 edges" |
| A-013 | low | `create_file` | trailing slash creates a regular file |
| A-017 | low | various | eight small response-shape items |

Already filed and extended with a root cause: **A-004** (`index(cancel)` vs `index(status)`). Read from the code by the explorer subagent: `cancel` reads only an in-process `AbortHandle` (`active_sync_abort`, set by `IndexProject::call`), `status` reads the cross-process index lock (`index_lock::peek`); a build held by another process has no handle here, so `cancel` answers `no_active_sync`. The code path is verified by reading; its fit to the observed case is inferred. Suggested fix: when the handle is empty, peek the lock and answer `running_elsewhere` with the holder pid.

## 3. Not sent, and why

- `run_command grep -rn <word> src` is not blocked. The Iron Laws block `cat`/`sed`/`awk` on source, not `grep`; the tester's brief assumed otherwise. Not a defect.
- A subagent's report that `references`/`call_graph` resolved a relative path under a fixture while `symbols` resolved at home was produced while the main tester had a fixture activated; A-010 and A-011 explain it.
- Reported by subagents and **not repeated** by the main tester, so not claimed: `edit_file` structural gate allowing a body rewrite that re-sends the `def` line; `edit_code insert` blank-line spacing and `insert` into an empty file (`symbol not found`, no hint); `call_graph` at default depth failing with LSP -32801 until `max_depth=1`; `references` answering a bare "Broken pipe (os error 32)" after a timeout; the `[cs-hint]` "Use edit_code for structural edits" firing twice on one call; `read_file` line-range gate needing `force`; `semantic_search` returning sliver chunks (`}`, `#[tokio::test]`); `doc(find, limit=100000)` returning all rows with no clamp notice; `read_file` accepting `../` and absolute paths outside the root (probably by design); `call_graph(max_depth=0)` printing `0 edges` (degenerate input).

## 4. Subagent flow (harness and plugin, not codescout bugs)

- **The reporting skill reaches subagents.** `Skill("codescout-companion:reconnaissance")` loaded in all three. It is written for a main session (session-log tracker, `append_entry`, a `.buddy` marker, a counter) and runs ~150 lines; the brief overrode its destination. A short subagent variant would fit.
- **codescout tools are deferred for subagents.** All three needed a `ToolSearch select:` round trip before the first call.
- **A-105 regression check:** `run_command` worked in both general-purpose subagents (shell runs, `cat` on source is blocked with a clear hint). Companion 1.22.3 holds.
- **Hooks and hints:** a reconnaissance nudge fired on the `Agent` dispatch after the skill had already been loaded; subagents saw `[cs-hint]` advisories on `edit_file` calls (one fired twice). Not repeated by the main tester.
- **Ledger sharing:** `get_guide("symbol-navigation")` told a fresh subagent it was "already delivered once to this ledger" because the parent's ledger is shared. Correct, but confusing for an agent that never saw it.
- **Ack gate in a subagent:** `git clean -fd` on a fixture returned a `pending_ack`, which a subagent replayed (the command was ordered and scoped to the fixture). Worth deciding whether a subagent may replay an ack for a command at all.
- **Concurrency:** 35 stream entries from four writers, no loss or duplicate seen. The real hazard is the shared default workspace (A-010, A-011): the main tester activated a fixture while subagents ran unpinned, which contaminated a few of their results; those are excluded above.

## 5. Not covered

`onboarding`, `cutover plan` on a catalog copy, `B-1..B-13` (the list was not found), 1 MB replacement strings, `@file_*` buffer overlap, `index build`/`reindex` (auto-index is off on purpose), Windows paths, non-Rust and non-Python language servers under load, `ask_session`, the Python test suite (no `pytest` installed in the fixture's environment).

## 6. Privacy

English; codescout behaviour only; fixtures and repository-relative paths only (`<repo>`, `<fixture root>`, `<outside-dir>`); no project, client or person names, hosts, ports, emails or secrets. On 2026-11-17 a scan for absolute paths, home-directory prefixes, e-mail addresses, host names, ports and secret words was run over every `.md` file in this folder except `raw/`. Remaining hits: the branch name `experiments-albert`, the word "localhost" in `environment.md`, and the words "tokens" and "secrets" in the rule text of `index.md`. No path, address or credential.
