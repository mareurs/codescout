# SDD ledger — plan: /home/marius/work/claude/codescout/.worktrees/measures-box/docs/superpowers/plans/2026-12-14-recon-friction-semantic-search-replay.md
Branch: feat/measures-box (worktree .worktrees/measures-box). Spec: docs/superpowers/specs/2026-12-14-recon-friction-semantic-search-replay-design.md
Pre-flight: T2 lists Candidate as consumed but uses none of it (labels are plain dicts) — no conflict. T4 consumes T2 labels and T3 lexical fns; T5 consumes T4 score/summarize — signatures agree.
Task 1: Ruling: test loader registers the module in sys.modules — @dataclass with deferred annotations reads sys.modules[cls.__module__]; plan did not say — a test-only change, none in production
Task 1: complete (commits 34ed669..3ab6199, tests: python3 -m pytest tests/test_recon_friction_replay.py -q → exit 0 — 3 passed in 0.05s (log: task-1-tests.log))
Task 2: complete (commits 3ab6199..ff31bc9, tests: python3 -m pytest tests/test_recon_friction_replay.py -q → exit 0 — 7 passed in 0.12s (log: task-2-tests.log))
Task 3: complete (commits ff31bc9..6a19c7d, tests: python3 -m pytest tests/test_recon_friction_replay.py -q → exit 0 — 9 passed in 0.08s (log: task-3-tests.log))
Task 4: Ruling: score rows carry an extra key `hit` (rank within top) so summarize can count hits without knowing top — plan listed no such key — none, additive
Task 4: complete (commits 6a19c7d..421612f, tests: python3 -m pytest tests/test_recon_friction_replay.py -q → exit 0 — 15 passed in 0.20s (log: task-4-tests.log))
Task 5: Ruling: run takes --repo (default: git top level of the script) so the 'labels inside the repo' refusal is testable without writing into the real repo — plan named no such option — none, additive. Live smoke 2 labels on the main checkout: ranks 2 and 2, no traceback.
Task 5: complete (commits 421612f..570d03b, tests: python3 -m pytest tests/test_recon_friction_replay.py -q → exit 0 — 18 passed in 0.33s (log: task-5-tests.log))
Task 6: pre-registered at ded5fdc6d, sha256 39bf59b3..., 33 labels, 4 skipped
Task 6: complete (steps 1-5; commits ded5fdc6d prereg, 49a0798eb measurement). Step 6 (struggle count) NOT done: all 33 transcripts exist but the plan defines no window rule. Ruling: stage 2 gate not met — registered win rule is void (lexical baseline matched 708-8742 of 9752 files in every case); report and stop per the prereg; no post-hoc baseline run. — cost if wrong: a better baseline might show wins we did not look for.
Final: review by Opus subagent (afab2af669dd693ae). Important findings, verified at the bytes, all fixed in b98a0d7c4 with tests RED->GREEN, suite 29/29, 8 mutants killed on a copy:
Final: fixed self_named matched generic stems (11/12 labels) — test_self_named_* RED->GREEN
Final: fixed labels guard ignored --root — test_run_refuses_labels_inside_the_searched_root RED->GREEN
Final: fixed rank counted chunks, rows kept no paths — test_rows_keep_the_result_paths... RED->GREEN (file_rank, paths added)
Final: fixed 8 unpinned behaviours — tests added; each mutant (hit<, self_win on hit, drop all, lexical all, buffer path/json_path, _outside p==r, close no wait) KILLED
Final: fixed measurement entry: median 5,748.5; self-naming reading withdrawn; superseded entry closed (d623fae92 new, 4fad50f43 close)
Final: minor (deferred): Mcp child not terminated if initialize raises (Mcp(...) outside try)
Final: minor (deferred): call_raw readline has no timeout
Final: minor (deferred): a stale index can return a path deleted from disk and score it as a hit
Final: minor (deferred): docstring says "letters" but the token regex also takes digits and underscore
Final: minor (deferred): run output omits query, truth and self_named per row
Final: Ruling: rerun after fixes used the same labels and the same registered rules; self_named was redefined after seeing results (a defect fix, not a tuning); no lexical baseline was changed — cost if wrong: the corrected self-naming split is post hoc
