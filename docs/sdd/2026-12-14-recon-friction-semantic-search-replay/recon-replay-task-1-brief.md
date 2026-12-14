> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 1 section after the line of dashes.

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

### Task 1: Candidates from the recon box

**Files:**
- Create: `scripts/evals/recon-friction-replay/replay.py`
- Test: `tests/test_recon_friction_replay.py` (loads `replay.py` by path with `importlib`)

**Interfaces:**
- Produces: `@dataclass Candidate(key: str, session_id: str | None, title: str, body: str, cited_paths: list[str])` and `def candidates(recon_dir: Path) -> list[Candidate]`.

- [ ] **Step 1: Write the failing tests** `test_candidates_keep_only_frictions_with_a_cited_path`, `test_cited_path_accepts_a_line_suffix`, `test_session_id_is_read_from_the_log_line` on fixture entries written to `tmp_path` (a friction with `` `src/a.rs:12` ``, a friction with no path, a `win` with a path). Assert one candidate, `cited_paths == ["src/a.rs"]`, `session_id` equal to the uuid after `codescout:`.
- [ ] **Step 2: Run** `python3 -m pytest tests/test_recon_friction_replay.py -q`. Expected: FAIL (module missing).
- [ ] **Step 3: Implement** `candidates`. The path pattern is a backticked token starting with `src/`, `crates/`, `tests/`, `scripts/`, `docs/` or `bundled/`, with an optional `:<digits>` suffix that is dropped. Only `entry_kind: friction` entries count.
- [ ] **Step 4: Run the tests.** Expected: PASS. Then run `python3 -c` over `docs/boxes/codescout/recon` and confirm it prints 37 candidates (the number verified on 2026-12-14; a different number means the box changed, so say so in the report).
- [ ] **Step 5: Commit** `git add -- scripts/evals/recon-friction-replay/replay.py tests/test_recon_friction_replay.py`, then commit by pathspec.

