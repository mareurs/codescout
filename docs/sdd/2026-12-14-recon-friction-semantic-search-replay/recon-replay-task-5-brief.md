> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 5 section after the line of dashes.

# Recon-friction replay, stage 1: Implementation Plan

**Goal:** Measure, for the plan drifts recorded in `docs/boxes/codescout/recon/`, whether `search_by_description` puts the contradicting file in its top 5, against a lexical baseline.

**Architecture:** One Python module, `scripts/evals/recon-friction-replay/replay.py`, with pure functions (candidate extraction, label validation, lexical baseline, scoring, Wilson interval) and a thin CLI. Search goes through an injected function, so tests need no index. The MCP client is a copy of the one in the attached `run.py` of the `measures/semantic-search` probe (that file is a probe attachment and must not change).

**Tech Stack:** Python 3 standard library, `git grep`, pytest. Tests run by the Python lane of `./scripts/gate.sh`.

**Spec:** `docs/superpowers/specs/2026-12-14-recon-friction-semantic-search-replay-design.md`

## Global Constraints

- Labels (`query`, `truth`) are fixed before the first search and never edited after a result; the label file lives outside the repository until registered with its SHA-256.
- Search: `search_by_description`, limit 10, `include_docs` false, hit = first truth file within top 5.
- A friction whose truth file is absent from the checkout is dropped from the rate and counted.
- A truth file name occurring in the query makes the case a self-win; report wins both with and without self-wins.
- Rates carry a Wilson 95% interval (z = 1.96). One run per case.
- Work in `.worktrees/measures-box`. No push.

## Review Focus

- A truth file deleted since the friction: dropped and counted, not scored as a miss.
- A query that names its truth file: reported as a self-win, apart from real wins.
- A friction with several truth files: the rank is that of the first one found.
- A search answer over the inline budget (a buffer envelope, not a result list): read the paths from the buffer, never score it as a miss.
- A label file inside the repository: refused.

---

### Task 5: Search client and CLI

**Files:** Modify `replay.py`, test file.

**Interfaces:**
- Produces: `class Mcp` (`__init__(binary, cwd)`, `search(query, project_id, limit) -> list[str]`, `close()`), copied from the probe's `run.py` including its buffer-envelope branch; `def main(argv: list[str]) -> int` with `run LABELS --root PATH [--top 5] [--json]` and `candidates RECON_DIR`.

- [ ] **Step 1: Write the failing tests** `test_cli_candidates_prints_one_json_line_per_candidate` (subprocess, `python3 -I`, fixture dir), `test_run_refuses_labels_inside_the_repo`, and `test_search_reads_paths_from_a_buffer_envelope` (build `Mcp` with `Mcp.__new__`, replace `call_raw` with a fake that first answers `{"output_id": "@tool_x", ...}` and then `"12 lines\n\n[\"a.rs\", \"b.rs\"]"`; assert `search` returns `["a.rs", "b.rs"]`).
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement** `main`. `run` prints the `summarize` dict and one line per row; with `--json` the full rows. It records `git rev-parse --short HEAD` of `--root` and `codescout version` in the output header.
- [ ] **Step 4: Run.** Expected: PASS. Then one live smoke: two hand-written labels (outside the repo) against `/home/marius/work/claude/codescout`, confirm a rank or `None` per row and no traceback.
- [ ] **Step 5: Commit.**

