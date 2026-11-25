---
kind: entry
status: open
title: 'bundled/ move: small residue in history text, comments and names'
created: 2026-11-23
entry_kind: note
log:
- '2026-11-23 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
status_since: 2026-11-23
topics:
- bundled-folder
---

Minors of the `bundled/` move that are cosmetic or historical; none blocks anything.

- 19 files of `docs/superpowers/plans/` and 6 of `docs/superpowers/specs/` were repointed because the audit flags a dead backticked path in a non-archived document. The final review read every added line: none quotes a past terminal output or commit subject. A few executed plans now say `Create: bundled/write_targets.py` where the file was created in `scripts/` (a mild historical inversion). Records under `**/archive/**`, `**/evidence/**`, `.codescout/measurements/**` and `docs/evals/data` keep the old paths on purpose (hashed or quoted evidence).
- `CHANGELOG.md:49` ([Unreleased]) and `src/prompts/mod.rs:3516` (a doc comment: `./scripts/fmt-mine.sh`, true at the time) carry history; the first uses today's path.
- `tests/test_pid_alive.py:29` names a local variable `scripts` that now receives `BUNDLED`.
- `bundled/*.py` now ship in the crate and cite `docs/issues/...` and `scripts/mutation-probe.sh` in comments; dangling only for a crates.io reader.
- Lesson: a repoint of a path over a namespace must exclude archives, hashed evidence and measurement logs up front (the first pass rewrote 63 such files and broke manifest hashes; undone in `e38b71104`). The dry-run exclude list for the next move: `docs/evals/data/**`, `docs/research/data/**`, `docs/trackers/**/evidence/**`, `.codescout/measurements/**`, `**/archive/**`.
