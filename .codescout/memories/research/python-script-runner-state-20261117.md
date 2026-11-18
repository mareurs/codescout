# Python script runner, the residuals box and the ledger refactoring: state (rewritten 2026-11-18 evening; read this first after a compaction)

Controller session `305b2f32-c048-42f9-a16d-0fdd4ef56073` (account `.claude`). Everything below is merged into `experiments` (local); NOTHING is pushed. `experiments` head when this was written: `4d813e6ca`.

## Where the open items live
The stream `docs/trackers/streams/residuals/` (box `residuals`). Start with `codescout box residuals`: readme, hot view (8 open residuals), verbs. Four directions as the enum field `direction`: `collections`, `box`, `code-mode`, `memory-and-surface`. Entry kinds: residual, measurement, finding, script, decision. Statuses: open, blocked (needs `revisit_by`), done, wontfix.
- File an entry: `codescout box residuals add < entry.json` (`entry_kind`, `title`, `body`, optional `status`, `fields: {direction, source}`). It refuses a live entry with the same title; the box commits the new entry alone through a private index (one commit per run).
- Measure: `codescout box residuals measure-usage [--days N] [--dry-run]` reads `.codescout/usage.db` read-only and files a `measurement`. First one filed: `2026-11-18-usage-doc-actions-through-mcp-and-codescout-py-runs-14-days` (14 days: `doc` through MCP 6132 calls from 131 sessions, `codescout py` 60 runs from 7 sessions; run counts are lower bounds).
- Check: `codescout box residuals check`. Reasoning that every entry needs its `source` and `direction` is in the stream readme.

## What exists (merged into `experiments`)
- The door `codescout call doc`, the runner `codescout py` (venv outside the checkout), the link directory on PATH in `run_command` children, the guide `get_guide("scripting")`. Spec: `docs/superpowers/specs/2026-11-17-python-script-runner-design.md`, last section = current design and Known limits.
- Residuals wave (fast-forward `c204a1f66`): manifest include lines refused, SIGINT/SIGTERM/SIGHUP forwarded (a terminal Ctrl-C reaches the script once on Linux), three review rounds. Notice 26.
- `/tmp` inode leak (`ec6b6e889`): `scripts/gate.sh` sweeps `/tmp/codescout-native-provenance-test-*` older than a day once per run; bug mitigated, not fixed (every test process still makes one). A cleanup removed 71465 directories (inodes 13% to 5%).
- Windows lane (`60cd2553d`): the box commit tests and three cfg-dependent lints; clippy exits 0, Wine `cli::py::` 34/34. Tracker `WIN-38`, bug archived.
- The residuals box (`1b24c2173`). Notice 29.

## Not done, and whose it is
- Project 2 (taking `doc` actions out of the MCP surface): not started; the residual `Project 2 has a baseline but no decision rule` says what is missing.
- No live run on Windows; CI windows-gnu not read on a fixed head; the four box tests gated to unix not run on Windows; whether `codescout box` is meant for Windows is the box owner's call (session `codescout-e9`).
- Open bugs: `3da0c4251d56a2b9` (find hints count main twins in a worktree session), the CLI doc verbs skip the audit stamp, `8c079ea350fba9a6` (`edit_code` insert before a function leaves a blank line after an attribute; rustfmt rejects it).
- The non-Linux signal path was never compiled; four runner `eprintln!` calls can panic on a hung-up terminal.
- The effort-steering tracker README note about the pins was skipped (another session had uncommitted edits there). The pins decision itself is recorded.

## How to work here (procedures that held)
- Integration: worktree off `experiments` (`git worktree add .worktrees/<name> -b <branch> experiments`), edit there, commit, run `./scripts/gate.sh --check` detached (`setsid nohup bash -c '...' &`, log in `/tmp`, wait with `until grep -q GATE_EXIT`), merge `experiments` into the branch, re-gate when the delta touches code (`git diff --stat <gated> HEAD -- src scripts tests crates Cargo.toml Cargo.lock` is empty for a docs-only delta), then `git merge-base --is-ancestor experiments <branch>` and `git merge --ff-only <branch>` in the main checkout, then `scripts/worktree-remove.sh .worktrees/<name>` and `git branch -d`. `experiments` moved between gate and fast-forward in three of four integrations, so expect two merges.
- Commits in the shared checkout: `git add <paths>`, `git diff --cached --name-only`, `git commit -m ... -- <paths>`. Never an index commit; other sessions' staged paths sit there.
- `doc`, `edit_file` and `memory` writes in the main checkout need `workspace="/home/marius/work/claude/codescout"` pinned when a worktree workspace is active. A file missing from the catalog (42 unindexed) is edited with `edit_file`, not `doc`.
- `run_command` refuses a loop with a pipe, `sed -i` on source and `rm -rf` without an `@ack_*` handle; a `/mcp` kills the server's background jobs.
- A Windows result is evidence for the tree it ran on: re-run Wine and clippy on the merged tree. A compile error in the lib test target hides the lints behind it.
- Reviewers: Opus, told to load `codescout-companion:reconnaissance` and `buddy:security-ibex`; the fix loop resumes the implementer; the reviewer for round 3 can be the round-2 reviewer.

## SDD ledger (git-ignored)
`<main checkout>/.superpowers/sdd/2026-11-17-python-script-runner/`: `progress.md`, `residuals-*` reports, `residuals-rereview{,-2,-3}.md`. Trust the ledger and `git log`.

## Lessons
- Subagents must never `workspace(activate)`; pin `workspace=<abs>`.
- The live check found what 5 review rounds did not (PYTHONSAFEPATH inherited by git hooks): run the real shape, not only the tests.
- A reviewer's reproduction beat the implementer's mutation list twice (Latin-1 bypass; Ctrl-C twice; hangup as session leader): keep a reviewer who runs the binary.
- Merging `experiments` into a branch can push the tool-surface budget over: re-run the gate after every merge.
