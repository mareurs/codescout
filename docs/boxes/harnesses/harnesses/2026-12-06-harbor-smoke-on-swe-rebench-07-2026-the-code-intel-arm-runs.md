---
kind: entry
status: live
title: 'Harbor smoke on swe-rebench-07-2026: the code-intel arm runs, but its agent used only Bash and no codescout tool'
benchmark: ibragim-badertdinov/swe-rebench-07-2026
created: 2026-12-06
entry_kind: finding
evidence: primary
harnesses:
- Claude Code
- codescout
- Harbor
log:
- '2026-12-06 live created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
retrieved: 2026-12-06
source: harbor run, jobs smoke-bare-1, smoke-bare-2, smoke-ci-1 in /home/marius/work/claude/harbor-eval-data/jobs
status_since: 2026-12-06
---

**Valid:** conditional — codescout's served instructions or tool set change, Claude Code changes its tool-search default, or Harbor changes how claude-code takes an MCP config

**Claim:** Harbor 0.28.0 can run the Stage 4b comparison (bare Claude Code against Claude Code + codescout with 7 `--only-tool` tools) on Harbor datasets with flags only; the attached kit does it. In the first smoke pair the code-intel agent had the 7 tools loaded and the server instructions in context, and made 0 codescout calls: all 8 of its calls were Bash `grep` and `sed -n`, as in the bare arm.

**Method (2026-12-06):** dataset `ibragim-badertdinov/swe-rebench-07-2026` (111 tasks: Rust 25, TypeScript 24, Java 21, Go 21, Python 20; prebuilt Docker Hub images; 1 CPU and 4 GB per task). Task `agno-agi__agno-8148` (Python, Debian 12, glibc 2.36). Model `anthropic/claude-sonnet-5-5`, Claude Code 2.1.337 installed by Harbor, OAuth token, 1 sample per arm. Both arms: web tools off, `ENABLE_TOOL_SEARCH=false`, no plugins, no hooks, `--max-budget-usd 5`. Code-intel arm: the codescout bundle at 76794ee76 mounted read-only at `/opt/cs`, `--mcp-config` with `codescout start --only-tool` ×7. Counts come from Claude Code's session log (`summarize.py`), not from Harbor's trajectory. The kit and its README are attached; data, bundle and jobs live in `/home/marius/work/claude/harbor-eval-data/` (not in git).

**Numbers:**

| Job | Arm | Reward | Cost | Input tokens | Calls | codescout calls |
|---|---|---|---|---|---|---|
| smoke-bare-1 | bare | EXC:NetworkConnectionError | $0 | 0 | 0 | 0 |
| smoke-bare-2 | bare | 0.0 | $0.237 | 368,180 | 8 Bash | 0 |
| smoke-ci-1 | code-intel | 1.0 | $0.274 | 416,662 | 8 Bash | 0 |
| smoke-ci-2 | code-intel + pre-built index | 0.0 | $0.187 | 672,508 | 13 Bash | 0 |

- Positive control for the wiring: the code-intel session lists all 7 `mcp__codescout__*` tools, no `ToolSearch`, server `codescout` `connected`, and the "Iron Laws" instructions.
- In the task container: `tools/list` 7 tools, 12,219 bytes; instructions 927 bytes; pyright `references` answered in 13 s from cold.
- The bare failure is a real one: the agent fixed `team/_run.py`, but the test patches `agno.team._tools._route_requirements_to_members_stream`, which never got the dependencies (`KeyError: 'dependencies'`).
- `search_by_description` returned 0 results with the hint `Run index(action="build")`, a tool the arm withholds. `codescout index` on agno (4,684 files, 52,546 chunks) was killed after 1,047 s at 1 CPU / 4 GB; it finished in 1,273 s at 8 CPUs / 16 GB and in 792 s at 16 CPUs / 24 GB ([[2026-12-06-codescout-index-of-a-4-684-file-python-repo-is-killed-at-4]]).

- smoke-ci-2 ran with the index pre-built on the host (`prebuild_index.sh`, copied in by `cs-mcp`); in the same container limits `search_by_description` then answered in 2 s at a 1.98 GB cgroup peak. The agent still made 0 codescout calls. Its searches were precise names from the issue (`grep -n "_route_requirements_to_members\|_aroute_requirements_to_members" _run.py`), scoped to one file, while the helpers the test patches live in `team/_tools.py`; a project-wide `references` or `symbols(name=...)` would have shown them. It also spent 2 calls on `git diff .gitignore` and `git checkout .gitignore`, undoing codescout's own edit ([[2026-12-06-codescout-start-appends-8-lines-to-a-project-s-tracked]]).

**Caveats:** n=1 per arm, one task: the 1.0 against 0.0 is noise until repeated. smoke-bare-1 failed because Harbor forwarded the host's `ANTHROPIC_BASE_URL` (a local proxy at `localhost:8082`) into the container; `run_arm.sh` now unsets it. `codescout start` appends 8 lines to the task repository's tracked `.gitignore`; this verifier grades in place, so the grade does not change.

**For codescout:** Availability is not use. With the tools loaded up front and the instructions read, Sonnet 5.5 still navigated with `grep` and `sed`, as in the 2026-11 Setup A/B cs screen (1 `references` call, 0 `call_graph`, 0 `symbol_at` in 12 runs). A Stage 4b comparison on this setup measures first whether the agent picks the tools at all, then the cost of the definitions. `search_by_description` cannot work in this arm until the index exists before the agent starts.
