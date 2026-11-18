# Python script runner (`codescout py`): execution state (rewritten 2026-11-18, read this first after a compaction)

Controller session `305b2f32-c048-42f9-a16d-0fdd4ef56073` (account `.claude`). Nothing is pushed. Nothing is merged into `experiments`: the operator decides the merge.

## What it is
`codescout call doc '<json>'` (generic door over `Artifact::call`), `codescout py` (runner, env, helper module `from codescout import doc`), `codescout` on PATH in `run_command` children (link directory), pull-only guide `get_guide("scripting")`. Project 2 (removing `doc` actions from the MCP surface) is NOT started; it waits for a usage measurement.

## Where
- MERGED into `experiments` 2026-11-18 (fast-forward to `f5f6dc19b`, docs commit `8efe3eb20`), nothing pushed. The worktree and branch `feat/script-runner-20261117` are removed. The SDD ledger and reports are kept at `<main checkout>/.superpowers/sdd/2026-11-17-python-script-runner/` (git-ignored). Binary rebuilt in the main checkout at 10:00; `command -v codescout` in a `run_command` resolves to the link directory (live check passed). Notice 16 posted to the other sessions.
- Residuals wave R MERGED into `experiments` 2026-11-18 (fast-forward to `c204a1f66`, nothing pushed; worktree and branch removed; notice 26). Done: manifest include lines refused (wide spellings, encodings; a BOM-less, undeclared, non-UTF-8 manifest is refused), SIGINT/SIGTERM/SIGHUP forwarded (kernel-sent group signals are not forwarded again on Linux, so a terminal Ctrl-C reaches the script once; a hangup is forwarded when the runner leads its session), m-new-2, `scripting` in the get_guide description (budget headroom 5 bytes). Three review rounds (reports `residuals-rereview{,-2,-3}.md` in the SDD directory). Known limits are in the spec's last section: killpg from another process and a non-Linux Ctrl-C reach the child twice; a signal in the microseconds after the child ends is lost; other `eprintln!` calls in the runner can panic on a hung-up terminal (run.rs, env.rs). Operator decided: old registration pins of `live_control.py` stay as they are. Not done by decision: Windows clippy errors, `/tmp` inode leak.
- Spec `docs/superpowers/specs/2026-11-17-python-script-runner-design.md` (id `b2b59212e0646e0b`): the last section "Amendments from the build and its reviews (2026-11-18)" is the current design. Plan `docs/superpowers/plans/2026-11-17-python-script-runner.md`.
- Ledger (git-ignored): `<worktree>/.superpowers/sdd/2026-11-17-python-script-runner/progress.md`, plus `final-review-findings.md`, `fix-wave-{1,2,3}-*.md`, `fix-wave-*-rereview.md`. Trust the ledger and `git log`.

## State
Tasks 1-6 complete and reviewed. Final review + 5 fix waves + 3 scoped re-reviews done (waves 2-5 were operator-approved design changes or controller rulings: venv moved to `~/.local/state/codescout/venvs/<16 hex of SHA-256 of the canonical root>/`, uv `--no-config`/cwd outside the repo, `py clean`, umask 002, `-P` instead of `PYTHONSAFEPATH`). Gate `./scripts/gate.sh --check` green at the code HEAD. Task 7: gate, ignored uv test, live script (doc.create + doc.get, exit 0), real `git commit` from a py child (Session-Id trailer, hold check OK) and `usage.db` check (`input_json` filled 144/144) are DONE; spec and bug `a90527442fa36089` updated. NOT done: the `run_command` PATH link live check (a build in a worktree does not replace `~/.cargo/bin/codescout`, which points at the MAIN checkout's `target/release`), and the announcement (`session-bridge:announcing-changes`), which waits for the merge and a rebuild in the main checkout.

## Next
1. DONE: merge, rebuild, `/mcp`, PATH live check, announcement, bugs `1e665fdadfd8bf4d` and `d4c282f43169de50` closed (fixed, with SHA and patch-id).
2. Decided 2026-11-18: the old registration pins of `tools/setup-ab-eval/live_control.py` stay (frozen records of finished campaigns); accepted-by-ruling items are in the ledger.

## Final-report items
No signal handling in `codescout py` (installer can outlive a killed runner); `-r`/`-c` manifest lines read files beside the manifest (documented; the stamp does not cover them); caller `HOME`/`XDG_STATE_HOME` trusted; a user who can write above `venvs` can swap it after the check (accepted); Python 3.10 and older run without `-P`; Windows built and unit-tested under Wine, no live run; three old Windows-only clippy errors (`event_create.rs`, `lsp/client.rs`, `derived/worktree.rs`); `/tmp` test-dir inode leak bug (open); static-slice headroom about 1 char; `buddy/data/gates.md:33` in claude-plugins copies the old Law 6 text; minors m-new-1, m-new-2, m-a; `get_guide` description omits `scripting`; bug `3da0c4251d56a2b9`; project 2 waits for the measurement; `codescout box` (peer spec `2026-11-17-box-pattern-design.md`) builds on this after the merge.

## Lessons
- Subagents must never `workspace(activate)`; pin `workspace=<abs>`; `run_command` cwd = `.worktrees/script-runner-20261117`.
- A `/mcp` kills the server's background jobs; run long gates detached (`setsid nohup ... > log`).
- A green gate compiled but did not RUN Windows tests: run `scripts/build-windows.sh test --lib -- cli::py::` (Wine) for anything touching paths or `join_paths`.
- The live check found what 5 review rounds did not (PYTHONSAFEPATH inherited by git hooks): run the real shape, not only the tests.
- Merging `experiments` into a branch can push the tool-surface budget over (the enum value `"scripting"` costs 12 chars): re-run the gate after every merge.
