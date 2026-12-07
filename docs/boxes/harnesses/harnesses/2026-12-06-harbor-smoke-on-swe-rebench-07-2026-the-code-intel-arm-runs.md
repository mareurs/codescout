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

**Update 2026-12-07 (kit):**

- **Embedder.** The code-intel arm now uses CodeRankEmbed, this host's daily model, for the index and the queries alike: `$INDEX_DIR/embed.env` goes to the build container and `cs-mcp` sources it in the trial. The GPU server (`codescout-dense-amd`, llama.cpp on ROCm) listens on `127.0.0.1` only and ufw drops container-to-host traffic, so a relay container (`cs-embed-relay`, `alpine/socat`) on the server's network publishes `172.17.0.1:48091`; Docker's NAT carries it past ufw. Verified from the default bridge and from a new user network; in the nanobot-4048 container `search_by_description` answered in 1 s and returned `_run_with_retry` (`nanobot/providers/base.py:772`). Recipe in the attached README § Embedder.
- **Build times, CodeRankEmbed, 3 streams sharing the GPU at 8 CPUs each:** nanobot-4048 127 s alone (CPU MiniLM: 262 s); codex-lb-744 611 s; gleam-5797 578 s; fallow-762 1,016 s; deepagents-3866 1,056 s; agno-8148 1,736 s (CPU MiniLM at 16 CPUs: 792 s); apm-1553 2,312 s; perry-3982 3,001 s (CPU MiniLM at 16 CPUs: 1,970 s); ruff-25414 3,593 s. The GPU path buys the stronger model (about 137 M parameters, 768 dimensions, against about 22 M), not speed; where its time goes was not profiled.
- **A host suspend breaks every long job and looks like a hang.** KDE's idle suspend (2026-12-06 19:55 to 07:32 local) froze the bare screen and the index builds. At the resume Harbor saw 11.6 hours pass: gleam-5797 and gleam-5798 got `AgentTimeoutError` (`agent_execution` about 41,860 s against a 3,000 s limit), and harbor-1764 lost its container. The GPU server restarted at the resume, and three index builds then skipped 226 to 230 chunks each and still exited 0; one (codex-lb) was marked complete. Fixes: long jobs run under `systemd-inhibit --what=sleep:idle --mode=block`, and `prebuild_index.sh` refuses an index whose `last_sync_skipped_count` is not 0. The three trials are invalid and get a re-run.
- **Bundle at codescout 1b134bc2c** (was 76794ee76). It carries `792a4b672` (activation ignores go to `.git/info/exclude`): in the nanobot-4048 container `git status --short` is empty before and after `codescout start`, so the agent no longer sees a changed `.gitignore` ([[2026-12-06-codescout-start-appends-8-lines-to-a-project-s-tracked]], closed fixed). It also carries `270fc2857` (bounded ONNX micro-batch in `LocalEmbedder`), which touches only the local CPU path, so the CodeRankEmbed indexes built with 76794ee76 stay valid.

**Bare screen 2026-12-07 (screen-bare-1 + screen-bare-1b):** 30 Python and Rust tasks (one per repository, then a second task of 4 repositories; `screen-tasks.txt`), k=3, Sonnet 5.5, bundle not mounted. 97 trials, $18.50; 90 valid, 0.65 passed. Seven trials were infrastructure failures and were run again: 3 crossed the host suspend, and 4 hit Harbor's 360 s agent-setup limit (`AgentSetupTimeoutError`) while the index builds loaded the host. Setups that finished took 124 to 342 s, so `run_arm.sh` now passes `--agent-setup-timeout-multiplier 3`; setup is outside the measured run. Per task (all n=3): 15 at 1.00, 6 at 0.00, and 10 in the 30-70% band: nanobot-4129, marimo-9626, hermes-webui-3069, perry-3982, turso-7117 at 0.33; agno-8148, any-llm-1121, notebooklm-py-826, verl-6506, oxc-22623 at 0.67 (5 Python, 5 Rust). Band cost per trial: mean $0.181, SD $0.066 over 30 trials. Three samples are a noisy screen: a task with a true rate of 0.9 scores 2 of 3 or less 27% of the time. Rows: attached `screen-all.jsonl`.

**Full arm 2026-12-07 (kit):** a third arm, `full`, runs codescout as used daily: every tool, plus codescout-companion at claude-plugins `3361e9aee` (shell hooks, the mod with the native-tool guards and redirects, the skills), loaded through `CLAUDE_CODE_PLUGIN_DIRS` from a pinned, read-only copy (`plugin.sh`). Bundle 1b134bc2c, CodeRankEmbed index, `ENABLE_TOOL_SEARCH=false`, as in code-intel. The hooks need `node`, which no task image has: `PATH` starts with `/opt/cs/hookbin` (`node`, `codescout` only). Two smokes on nanobot-4129 (bare screen: 1 of 3):

| Job | Reward | Cost | Turns | Calls | codescout calls |
|---|---|---|---|---|---|
| smoke-full-1 | 1.0 | $0.327 | 13 | 12 | 12: `edit_file` 4, `read_file` 3, `run_command` 2, `symbols` 1, `references` 1, `edit_code` 1 |
| smoke-full-2 | 0.0 | $0.219 | 16 | 15 | 15: `read_file` 4, `run_command` 4, `grep` 2, `edit_code` 2, `edit_file` 2, `symbols` 1 |

- In smoke-full-1 the skill listing, the mod's tool advice, `[cs-verified]` context and the Stop hooks were present, but SessionStart printed nothing: the companion finds the server by `/codescout/` on its command and args, and the MCP command was `cs-mcp` ([[2026-12-07-companion-session-start-stays-silent-when-the-codescout-mcp]]). The arm now starts `/opt/cs/bin/codescout-mcp`, a link to `cs-mcp`; in smoke-full-2 SessionStart added 1,913 bytes (the bootstrap, onboarding and rules text a new user sees). The agent called neither `workspace` nor `onboarding`.
- With the plugin, every call of both smokes went to a codescout tool; the code-intel smokes (another task, agno-8148) made 0 codescout calls of 8 and of 13. Two trials show that the arm works; they measure nothing about cost or pass rate.

**For codescout:** Availability is not use. With the tools loaded up front and the instructions read, Sonnet 5.5 still navigated with `grep` and `sed`, as in the 2026-11 Setup A/B cs screen (1 `references` call, 0 `call_graph`, 0 `symbol_at` in 12 runs). A Stage 4b comparison on this setup measures first whether the agent picks the tools at all, then the cost of the definitions. `search_by_description` cannot work in this arm until the index exists before the agent starts.
