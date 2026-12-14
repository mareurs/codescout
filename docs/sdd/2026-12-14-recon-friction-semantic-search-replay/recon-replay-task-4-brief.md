> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 4 section after the line of dashes.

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

### Task 4: Scoring and the Wilson interval

**Files:** Modify `replay.py`, test file.

**Interfaces:**
- Consumes: label dicts (Task 2), `lexical_tokens`, `lexical_hits` (Task 3).
- Produces: `def wilson(k: int, n: int, z: float = 1.96) -> tuple[float, float]`; `def score(labels, root: Path, search: Callable[[str], list[str]], top: int = 5) -> list[dict]` (row keys `key, rank, lexical_found, win, self_win, dropped`); `def summarize(rows: list[dict]) -> dict` (keys `n, dropped, hit_at_top, wins, self_wins, wins_excl_self, hit_interval`).

- [ ] **Step 1: Write the failing tests** `test_wilson_5_of_20` (equals (0.112, 0.469) within 0.001), `test_wilson_zero_n_is_0_1`, `test_a_missing_truth_file_is_dropped_not_missed`, `test_win_means_truth_in_top_n_and_not_in_lexical_hits`, `test_self_named_win_is_counted_apart`, `test_first_truth_file_sets_the_rank`.
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement.** `rank` is the 1-based position of the first path equal to any truth file, else `None`. A row is `dropped` when no truth file exists under `root`. `win` = rank within `top` and no truth file in the lexical hits; `self_win` = `win` and the label's `self_named`.
- [ ] **Step 4: Run.** Expected: PASS.
- [ ] **Step 5: Commit.**

