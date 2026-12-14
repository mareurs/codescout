> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 2 section after the line of dashes.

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

### Task 2: Labels, self-named, registration

**Files:** Modify `replay.py`, `tests/test_recon_friction_replay.py`.

**Interfaces:**
- Consumes: `Candidate` (Task 1).
- Produces: `def self_named(query: str, truth: list[str]) -> bool`; `def load_labels(path: Path, repo_root: Path) -> list[dict]` (each `{key, query, truth, self_named}`; raises `ValueError` for a path inside `repo_root`); `def register(path: Path, repo_root: Path) -> str` (SHA-256 hex).

- [ ] **Step 1: Write the failing tests** `test_self_named_true_when_a_truth_basename_or_stem_is_in_the_query` (query "ast_chunker splits files", truth `src/embed/ast_chunker.rs` → True; query "chunks follow syntax", same truth → False), `test_labels_inside_the_repo_are_refused`, `test_register_prints_the_sha256_of_the_file_bytes`.
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement.** `load_labels` recomputes `self_named` and ignores the stored value. Reject a label with an empty `truth` or `query`.
- [ ] **Step 4: Run.** Expected: PASS.
- [ ] **Step 5: Commit** (exact paths).

