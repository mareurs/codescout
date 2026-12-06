# Harbor kit: bare Claude Code against Claude Code + codescout (code-intel)

The runner is Harbor (`uv tool install harbor`; 0.28.0 on 2026-12-06), the harness that the
HarnessTax and Terminal-Bench studies use. Harbor runs Claude Code inside each task's own
container and grades the trial with the task's verifier. The two arms differ only in flags.

| File | What it does |
|---|---|
| `bundle.Dockerfile` | Builds a portable bundle: codescout (`--features local-embed`, built on Debian 12 with the `__isoc23_*` shim and an rpath to `lib/`), rust-analyzer, node, pyright, and their non-glibc libraries. |
| `build.sh [<commit>]` | Builds the bundle from a clean clone of a codescout commit into `$DATA/bundle`, then adds the default embedding model and `cs-mcp`. About 3 minutes. |
| `cs-mcp` | The MCP command in the container. It sets `PATH` and a writable `FASTEMBED_CACHE_DIR`, because Harbor's MCP config drops `env`. |
| `mcp-code-intel.json` | The MCP config of the code-intel arm: `codescout start` with `--only-tool` for `read_file`, `symbols`, `references`, `symbol_at`, `call_graph`, `edit_code`, `search_by_description`. |
| `run_arm.sh <bare\|code-intel> <job> <task>...` | Runs one arm. Env: `CLAUDE_TOKEN_FILE` (required), `MODEL`, `K`, `N_CONCURRENT`, `BUDGET_USD`, `DATASET`, `EXTRA`. |
| `prebuild_index.sh <task>...` | Builds each task's semantic index on the host, in the task's own image and path, into `$DATA/index/<git HEAD>/`. Env: `CPUS` (8), `MEM` (24g). agno: 792 s at 16 CPUs. |
| `summarize.py <jobs dir>` | One JSON row per trial: reward (or `EXC:<type>`), cost, tokens, tool calls by name from Claude Code's own session log. |

## Layout

`$DATA` is the parent of `scripts/` (here `/home/marius/work/claude/harbor-eval-data`):
`datasets/` (from `harbor datasets download <name>`), `bundle/`, `jobs/`, `build/`.

## Steps

```bash
cd $DATA/datasets && harbor datasets download ibragim-badertdinov/swe-rebench-07-2026
scripts/build.sh                       # bundle from codescout HEAD
CPUS=16 scripts/prebuild_index.sh agno-agi__agno-8148   # the index search_by_description needs
CLAUDE_TOKEN_FILE=~/.config/s5/token scripts/run_arm.sh bare       smoke-bare agno-agi__agno-8148
CLAUDE_TOKEN_FILE=~/.config/s5/token scripts/run_arm.sh code-intel smoke-ci   agno-agi__agno-8148
python3 -I scripts/summarize.py jobs
```

## What both arms share (and why)

- `--ak disable_web_search=true`: the upstream fix of every task is public.
- `--ae ENABLE_TOOL_SEARCH=false`: unset, Claude Code 2.1.337 defers every MCP tool but
  `search_by_description` behind ToolSearch (mode "tst"), which costs a request at first use. In a
  daily profile the codescout-companion mod pins them. "false" loads every tool up front.
- `ANTHROPIC_BASE_URL` unset: Harbor forwards it, and on this host it names the local llm-proxy,
  which the container cannot reach.
- No plugins and no hooks: the companion's hard-deny hooks are off in both arms.
- Harbor's default `--permission-mode=bypassPermissions`; `--max-budget-usd` from `BUDGET_USD`.

## Known limits

- `search_by_description` needs an index, and the arm withholds the `index` tool. A build in the
  trial is not possible for a large repository (agno, 4,684 files: killed after 1,047 s at
  1 CPU / 4 GB; 1,273 s at 8 CPUs / 16 GB; 792 s at 16 CPUs / 24 GB). So `prebuild_index.sh`
  builds it on the host, `run_arm.sh` mounts `$DATA/index` at `/opt/cs-index`, and `cs-mcp`
  copies the index of the repository's `HEAD` into `.codescout` before the server starts. The
  arm's cost does not include the index build: say so in any write-up.
- `codescout start` appends 8 lines to the repository's tracked `.gitignore`. The SWE-rebench
  verifier grades in place, so the grade does not change, but the agent sees it (smoke-ci-2 spent
  2 calls on `git diff` / `git checkout .gitignore`).
- Task containers get 1 CPU and 4 GB (`task.toml`), so a language server is slow on a cold start
  (pyright `references`: 13 s on agno).
- The bundle needs glibc 2.36 or newer in the task image (Debian 12 base).
