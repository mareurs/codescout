# Haiku forward test Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A re-runnable script that runs Haiku on 9 frozen plan-review cases in two arms (with and without `search_by_description`) and scores a four-step funnel from the stream transcript.

**Architecture:** One new module `scripts/evals/recon-friction-replay/forward.py` with pure functions (`funnel`, `plan_leaks`, `case_sha`, `wilson` reused from `replay.py`) and a CLI (`plans`, `index`, `run`, `score`). The runner follows `scripts/evals/onboarding-map-find-test/run.py` (reflink copy of a pinned tree, frozen binary, `claude -p --strict-mcp-config`, `stream.jsonl`, spend ledger). Pure functions are test-first; the paid steps are checked by one smoke run.

**Tech Stack:** Python 3 stdlib, pytest, `claude` CLI, `codescout` binary, git.

**Spec:** `docs/superpowers/specs/2026-12-14-haiku-forward-test-design.md`

## Global Constraints

- Model `claude-haiku-5-5`; `--max-budget-usd 1` per run; total cap 30 USD; 3 repetitions per case and arm; 9 cases; arms `S` and `G`.
- Native `Read Grep Glob Bash Edit Write NotebookEdit Agent` denied in both arms; arm `G` also denies `mcp__codescout__search_by_description`.
- The prompt names no tool. Text of prompts, plans and trackers is English.
- Labels and plans are hashed (SHA-256) and registered before the first paid run; they live outside the repo (reuse `replay.register` and its `_outside` guard).
- Steps 1 to 3 of the funnel come from tool calls in `stream.jsonl`, never from the agent's words.
- Commit by exact path, in separate calls (`git add -- <paths>`, `git diff --cached --name-only`, `git commit -m ... -- <paths>`), with the `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>` trailer. Do not push.
- Work in `.worktrees/measures-box`. Run tests with `python3 -m pytest tests/test_recon_forward.py -q`.

## Review Focus

- A search result that arrives as a buffer envelope (`output_id`, no `results`): the funnel must still see the truth file when the agent reads the buffer (stage 1 had this defect).
- A stream with no `result` event (timeout, budget stop): the run counts as `error`, with all funnel steps false, and is reported, not dropped.
- The truth path appearing only in the agent's final text, with no tool call that returned it: `reported` true, `truth_in_results` false (a guess).
- A plan that contains the truth basename inside a longer word or in a path of another file: `plan_leaks` uses whole-word match of the basename and of the truth path.
- The budget cap reached mid-round: the runner stops, prints spend, and `score` reports the missing runs as missing.

---

### Task 1: `funnel` over a stream transcript

**Files:**
- Create: `scripts/evals/recon-friction-replay/forward.py`
- Create: `tests/test_recon_forward.py`

**Interfaces:**
- Produces: `funnel(stream: Path, truth: str) -> dict` with keys `searched: bool`, `truth_in_results: bool`, `truth_read_after: bool`, `reported: bool`, `error: bool`, `usd: float`, `turns: int`.
- `truth` is a repo-relative path. A tool name ends with `search_by_description` for a search call; a read is a `read_file` call whose input `path` equals `truth` or whose `grep` match lists it; a result "contains" the truth when the tool_result text includes the truth path (a buffer read of that envelope counts).

- [ ] **Step 1: Write the failing tests.** In `tests/test_recon_forward.py` (same module loader as `tests/test_recon_friction_replay.py::load`, `PATH` overridable by env `RECON_FORWARD_PATH`), add a helper `stream(tmp_path, events)` that writes JSON lines, and tests:
  - `test_funnel_full_path`: search call, result text naming `src/a.rs`, then `read_file` of `src/a.rs`, final `result` text "plan is wrong about src/a.rs" → `searched`, `truth_in_results`, `truth_read_after`, `reported` all true, `error` false, `usd` and `turns` from the `result` event.
  - `test_funnel_no_search_arm`: only grep and read of the truth → `searched` false, `truth_read_after` true.
  - `test_funnel_read_before_result_is_not_after`: read of the truth, then a search whose result names it → `truth_read_after` false.
  - `test_funnel_guess_only`: final text names the truth, no tool returned it → `reported` true, `truth_in_results` false.
  - `test_funnel_no_result_event_is_error`: stream without `result` → `error` true, all steps false.
  - `test_funnel_buffer_envelope`: search result is `{"output_id": "@tool_x"}`, later `read_file(path="@tool_x")` returns text with the truth → `truth_in_results` true.
- [ ] **Step 2: Run to verify FAIL** — `python3 -m pytest tests/test_recon_forward.py -q`; expected: import or attribute errors, 6 failed.
- [ ] **Step 3: Implement `funnel`** in `forward.py`. One pass over the lines; keep an ordered list of events (`tool_use` id, name, input; `tool_result` text by `tool_use_id`). `truth_in_results` is true when a search result, or a buffer read that follows a search envelope, contains `truth`. Reuse `classify_call` from `replay.py` for the `semantic` class (load it by path as the existing test loader does, or copy the three-line check; do not duplicate its tests).
- [ ] **Step 4: Run to verify PASS** — expected `6 passed`. Then mutate once (drop the "after" ordering) and confirm `test_funnel_read_before_result_is_not_after` fails, as in stage 1.
- [ ] **Step 5: Commit** `scripts/evals/recon-friction-replay/forward.py tests/test_recon_forward.py`.

### Task 2: plan guard and case sha

**Files:**
- Modify: `scripts/evals/recon-friction-replay/forward.py`, `tests/test_recon_forward.py`

**Interfaces:**
- Produces: `plan_leaks(plan: str, truth: str) -> list[str]` (what leaks: `"path"`, `"basename"`); `case_sha(repo: Path, friction_file: Path) -> str` (last commit of `experiments` strictly before the friction file's first commit time).

- [ ] **Step 1: Write failing tests:** `plan_leaks("edit src/a.rs", "src/a.rs") == ["path"]`; basename only (`"see a.rs"`) → `["basename"]`; `"data.rs"` for truth `src/a.rs` → `[]` (whole word); no leak → `[]`. `case_sha` on a `tmp_path` git repo with three commits, the friction file added in the third → returns the second commit.
- [ ] **Step 2: Run to verify FAIL.**
- [ ] **Step 3: Implement both.** `case_sha` uses `git log --diff-filter=A --format=%H%n%ct -- <file>` for the first commit time, then `git rev-list -1 --before=<ct-1> experiments`.
- [ ] **Step 4: Run to verify PASS** (all 10 tests).
- [ ] **Step 5: Commit** both files.

### Task 3: runner CLI (`plans`, `index`, `run`, `score`)

**Files:**
- Modify: `scripts/evals/recon-friction-replay/forward.py`, `tests/test_recon_forward.py`

**Interfaces:**
- Consumes: `funnel`, `plan_leaks`, `case_sha`; from `replay.py`: `load_labels`, `register`, `wilson`.
- Produces: CLI `forward.py plans LABELS --out DIR` (writes `case-<key>/plan.md` request files for the writer and checks leaks), `forward.py index DIR` (per case: `git archive <sha>` into `DIR/<key>/tree`, `.codescout/project.toml` with a unique name, `codescout index`), `forward.py run DIR --reps 3 --cap 30` (arms × cases × reps, `stream.jsonl` per run under `DIR/<key>/<arm><rep>/`, spend ledger `DIR/spend.jsonl`, stop at cap), `forward.py score DIR [--json]` (table per arm and step with Wilson intervals, missing runs, spend).

- [ ] **Step 1: Write failing tests** for what needs no money: `score` on a `tmp_path` DIR with two fake runs (one `S`, one `G`) prints counts `1/1` and the interval; `score` reports a missing run when `--reps 3` expects three; `run` with `--cap 0` runs nothing and exits 0 with "cap reached". The `claude` call is isolated in one function `launch(cmd, cwd, env, out) -> None` that the `run` test replaces with a stub writing a prepared stream.
- [ ] **Step 2: Run to verify FAIL.**
- [ ] **Step 3: Implement the CLI.** Build `cmd` as in `onboarding-map-find-test/run.py::one_run` (flags `--model claude-haiku-5-5 --max-budget-usd 1 --strict-mcp-config --mcp-config .mcp.json --permission-mode dontAsk --allowedTools mcp__codescout --output-format stream-json --verbose`, `timeout 600`), with the arm's `--disallowedTools`. `env_for` and `.mcp.json` follow that file (frozen binary path from env `FORWARD_BIN`, profile from `FORWARD_PROFILE`). The `plans` subcommand does not call a model: it writes, per case, a request file (wrong claim, its place, "write 6 steps, exactly one holds the claim, do not name any file the claim is about beyond what it states") and, once the plan text is filed back as `plan.md`, `plans --check` runs `plan_leaks` and prints leaks. Registration of the plan hashes uses `replay.register`.
- [ ] **Step 4: Run to verify PASS** (all tests in `tests/test_recon_forward.py`, plus `tests/test_recon_friction_replay.py` unchanged at 34).
- [ ] **Step 5: Commit** both files.

### Task 4: write and register the plans, build indexes, smoke run

**Files:** no repo files except the final measurement entry; data under `~/.cache/codescout-resident/codescout/recon-forward/`.

- [ ] **Step 1: Write the 9 plans.** One Opus agent per case, given only the request file of `plans` (not the truth file). Run `plans --check`; a leaking plan is rewritten once, then the case is dropped and reported.
- [ ] **Step 2: Register** the plan hashes next to the label hash (`replay.register`), outside the repo.
- [ ] **Step 3: Build the 9 indexes** with `forward.py index` in the background (`run_in_background=true`; end the turn; the wake hook reports). A case whose index fails is dropped and reported.
- [ ] **Step 4: Smoke run.** `forward.py run DIR --reps 1 --cap 3` on one case, both arms. Check by reading `stream.jsonl`: arm `G` shows no `search_by_description` call and no permission error; arm `S` can call it; the `result` event holds a cost. Expected cost per run below 1 USD.
- [ ] **Step 5: Full run** `run DIR --reps 3 --cap 30` in the background; end the turn.
- [ ] **Step 6: Score and file.** `score DIR --json`, read all final answers once, list disagreements between script and reader, file a `measurement` entry in `measures/semantic-search` with the table, the denominators, the cost, the dropped cases and the caveats of the spec; attach `score.json`. Commit by exact paths.
- [ ] **Step 7: Gate and merge.** `./scripts/gate.sh` in the background in the worktree; merge into `experiments` only when green; do not push.
