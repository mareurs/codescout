# Recon-friction replay, stage 1: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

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

### Task 3: Lexical baseline

**Files:** Modify `replay.py`, test file.

**Interfaces:**
- Produces: `def lexical_tokens(query: str) -> list[str]` (backticked words, then words of 6 or more letters, lower-cased, deduplicated, in order); `def lexical_hits(root: Path, tokens: list[str]) -> set[str]` (files `git grep -l -i -F` finds for any token, relative paths).

- [ ] **Step 1: Write the failing tests** `test_tokens_take_backticked_words_and_long_words` ("the `Foo` rewrite of parser" → `["foo", "rewrite", "parser"]`), `test_lexical_hits_lists_files_with_any_token` on a temp `git init` repo with two committed files.
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement** with `subprocess.run(["git", "-C", root, "grep", "-l", "-i", "-F", "-e", token])` per token. No token → empty set.
- [ ] **Step 4: Run.** Expected: PASS.
- [ ] **Step 5: Commit.**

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

### Task 5: Search client and CLI

**Files:** Modify `replay.py`, test file.

**Interfaces:**
- Produces: `class Mcp` (`__init__(binary, cwd)`, `search(query, project_id, limit) -> list[str]`, `close()`), copied from the probe's `run.py` including its buffer-envelope branch; `def main(argv: list[str]) -> int` with `run LABELS --root PATH [--top 5] [--json]` and `candidates RECON_DIR`.

- [ ] **Step 1: Write the failing tests** `test_cli_candidates_prints_one_json_line_per_candidate` (subprocess, `python3 -I`, fixture dir), `test_run_refuses_labels_inside_the_repo`, and `test_search_reads_paths_from_a_buffer_envelope` (build `Mcp` with `Mcp.__new__`, replace `call_raw` with a fake that first answers `{"output_id": "@tool_x", ...}` and then `"12 lines\n\n[\"a.rs\", \"b.rs\"]"`; assert `search` returns `["a.rs", "b.rs"]`).
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement** `main`. `run` prints the `summarize` dict and one line per row; with `--json` the full rows. It records `git rev-parse --short HEAD` of `--root` and `codescout version` in the output header.
- [ ] **Step 4: Run.** Expected: PASS. Then one live smoke: two hand-written labels (outside the repo) against `/home/marius/work/claude/codescout`, confirm a rank or `None` per row and no traceback.
- [ ] **Step 5: Commit.**

### Task 6: Labels, pre-registration, run, report

No new code; each step has a checkable result.

- [ ] **Step 1: Dispatch labelers.** Print the 37 candidates with `replay.py candidates`. Send them in batches of about 10 to fresh subagents (model Opus, per the reviewer rule in the user's CLAUDE.md). The brief gives the entry text and the label schema, forbids every search tool, and asks for `{key, query, truth}` only. Check each labeler transcript: no `search_by_description` or `grep` call. A labeler that searched is discarded and its batch redone.
- [ ] **Step 2: Assemble** `labels.json` in the scratchpad (outside the repo). Print `register`'s SHA-256.
- [ ] **Step 3: Pre-register.** File a `probe` entry in `measures/semantic-search` with the hypotheses, the rule (hit = first truth in top 5, win = not in lexical hits), the SHA-256 and the path of `replay.py`. Commit it before any search.
- [ ] **Step 4: Run** `replay.py run labels.json --root /home/marius/work/claude/codescout --json` three times. Rank may shift by one place between runs, so quote the range and read recall.
- [ ] **Step 5: Report.** Read every row whose rank is `None`, and every win, at the bytes. File one `measurement` entry naming the probe, the HEAD sha, the build, the index state, the counts, the intervals and the dropped cases. Attach `labels.json` (the reveal) and check its SHA-256 against the registered one.
- [ ] **Step 6: Struggle count (context only).** For frictions whose session transcript is on disk, count grep and read calls between the first mention of the claim and the correction. Skip the case when no transcript is found; the report says how many were skipped.
