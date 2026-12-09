# Stage 4b Harbor runs: reproduction manifest

Written 2026-12-08. Everything needed to repeat or extend the runs of the harnesses entry
`2026-12-06-harbor-smoke-on-swe-rebench-07-2026-the-code-intel-arm-runs`. Each fact below was read
from the files or commands named in it, not from memory. Times are UTC unless marked (Harbor's
`result.json` stores local time, UTC+2).

## Versions and SHAs

| Part | Value |
|---|---|
| codescout bundle (the code-intel and full arms) | commit `1b134bc2c84b339642511a5d58c971b6e74d34f3` (`bundle/codescout-commit.txt`), `codescout 0.15.0`, built `--features local-embed` by `build.sh` |
| bundle contents | rust-analyzer 1.99.1 (58cf8f9 2026-10-13), node v26.14.0, pyright 1.1.414; `sha256.txt`: codescout `46e676bb6598fe4269295c32322c641ec759a79f4eab1cf3262e40b49b497d0c`, rust-analyzer `e800226d398f8f8f501319b887bf04da8e14da877a2df382dc1bf6e4748b9839`, node `60d8c15fd5297c82b93afb606a1031a05abff9d2b7d00dc7db1a280198a774bb` |
| codescout-companion (the full arm) | claude-plugins commit `3361e9aeed9baba71456e77cbac5712ccafa1e45` (`plugins/codescout-companion/plugin-commit.txt`), pinned by `plugin.sh` |
| Harbor | 0.28.0 (`uv tool install harbor`) |
| Claude Code in the container | **2.1.337** for the first screen, the smokes and all 300 `pair-*` trials; **2.1.339** for all 45 `screen2-bare-1` trials. Unpinned, Harbor installs the latest. `run_arm.sh` now passes `--ak version=2.1.337` (`CLAUDE_VERSION` overrides). Count: 398 trial logs at 2.1.337 (every job except `screen2-bare-1`), 45 at 2.1.339 (443 in all) |
| model | `anthropic/claude-sonnet-5-5` (`claude-sonnet-5-5` in every session log) |
| dataset | `ibragim-badertdinov/swe-rebench-07-2026`, 111 tasks, local download in `datasets/swe-rebench-07-2026` (no version or ref in Harbor's job config). Content fingerprint: `cd datasets/swe-rebench-07-2026 && find . -type f \| sort \| xargs sha256sum \| sha256sum` = `09f2dd6b3de06e7a4a1488f5e12ab8ac751a48731c140a1f35b1862010d8a763` (781 files, 11 MB) |
| task images | pinned by digest in each task's `environment/Dockerfile` (for example `swerebenchv2/fallow-rs__fallow-824:v0.3.0@sha256:59c33e27...`) |
| embedder | `CodeRankEmbed-Q4_K_M.gguf`, sha256 `ffec660e2f514e9a6b2a1d3bd7085700b2160467d44c39c9359e316f9758628e` (90,032,224 bytes), on llama.cpp `rocm/llama.cpp:llama.cpp-b6652.amd0_rocm7.0.0_ubuntu24.04_server` (image `sha256:be175932c3c96e882dfbc7e20e0e834f58c89c2925f48b222837ee929dfc47ee`), flags `--embedding --pooling mean --ctx-size 65536 --batch-size 4096 --ubatch-size 4096 --parallel 16 --n-gpu-layers 999 --flash-attn on`; relay `alpine/socat` (`sha256:0e7fa20211dba39c1759e602901c4b0121a17ab626cdce7f2c001ad73a5f6771`); `embed.env` attached |
| host | Linux 7.3.6-zen1, 64 CPUs, 125 GB RAM, Docker 29.10.1, `uv` tool dir `~/.local/share/uv/tools/harbor` |
| kit | scripts attached to the entry; last changed in the commit that adds this manifest |

## What each job is

All jobs: Sonnet 5.5, `disable_web_search=true`, `max_budget_usd=5`, `ENABLE_TOOL_SEARCH=false`,
`--agent-setup-timeout-multiplier 3`, `ANTHROPIC_BASE_URL` unset, OAuth token from a file (never in
a command line, a log or the archive: 0 files of the archive hold a `sk-ant-` string).

| Job | What | Tasks (file) | k | Valid trials | Result |
|---|---|---|---|---|---|
| `screen-bare-1`, `screen-bare-1b` | bare screen 1 (30 Python and Rust tasks, one per repository, then a second task of 4) | `screen-tasks.txt`, `screen-rerun-tasks.txt` | 3 | 90 valid (97 run, 7 infrastructure failures re-run) | pass 0.65; 10 band tasks, `screen-all.jsonl` |
| `pair-bare-1`, `pair-ci-1`, `pair-full-1` | paired run, 3 arms | `band-tasks.txt` (10) | 10 | 100 each, 0 `EXC` | `pair-all.jsonl`; verdict `analyze_pair.py`: code-intel x1.37 [1.23, 1.53] inconclusive, full x1.75 [1.45, 2.20] kill |
| `screen2-bare-1` | bare screen 2 (the 15 unscreened Python and Rust tasks) | `screen2-tasks.txt` | 3 | 45, 0 `EXC` | `screen2-all.jsonl`; band: fallow-824, fallow-913, lisette-627, ironclaw-3735 |
| `smoke-*` | single-trial smokes (agno-8148; nanobot-4129 for the full arm) | | 1 | 1 each | see the entry |

Start and end times of the pair run (UTC): bare 10:27-17:09, code-intel 10:27-18:35, full 12:03-19:23
on 2026-12-07. `screen2-bare-1`: 2026-12-08 07:12-09:07 UTC (`result.json`: 09:12-11:07 local).

## Repeat it

```bash
# once
uv tool install harbor            # 0.28.0 on 2026-12-06 and 2026-12-08; pin it if the runs must match
cd $DATA/datasets && harbor datasets download ibragim-badertdinov/swe-rebench-07-2026   # then check the fingerprint above
scripts/build.sh 1b134bc2c84b339642511a5d58c971b6e74d34f3     # the bundle; add hookbin and the codescout-mcp link (build.sh does)
scripts/plugin.sh 3361e9aeed9baba71456e77cbac5712ccafa1e45    # the full arm only
# embedder: the GPU server and the relay of the README, "Embedder"; embed.env in $DATA/index-coderank
# indexes, per task (hours; CodeRankEmbed on the GPU; refuses a build that skipped a chunk)
INDEX_DIR=$DATA/index-coderank CPUS=8 MEM=20g systemd-inhibit --what=sleep:idle --mode=block scripts/prebuild_index.sh $(cat band-tasks.txt)
# the arms (the pair run: K=10 N_CONCURRENT=3)
CLAUDE_TOKEN_FILE=~/.config/s5/token K=10 N_CONCURRENT=3 systemd-inhibit --what=sleep:idle --mode=block scripts/run_arm.sh bare pair-bare-1 $(cat band-tasks.txt)
CLAUDE_TOKEN_FILE=~/.config/s5/token INDEX_DIR=$DATA/index-coderank K=10 N_CONCURRENT=3 systemd-inhibit --what=sleep:idle --mode=block scripts/run_arm.sh code-intel pair-ci-1 $(cat band-tasks.txt)
CLAUDE_TOKEN_FILE=~/.config/s5/token INDEX_DIR=$DATA/index-coderank K=10 N_CONCURRENT=3 systemd-inhibit --what=sleep:idle --mode=block scripts/run_arm.sh full pair-full-1 $(cat band-tasks.txt)
# the verdict
for j in pair-bare-1 pair-ci-1 pair-full-1; do python3 -I scripts/summarize.py jobs/$j; done > pair-all.jsonl
python3 -I scripts/analyze_pair.py pair-all.jsonl
```

## Where the data is

- In git (this directory): the scripts, the task lists, `embed.env`, the per-trial rows of the three
  stages (`screen-all.jsonl`, `pair-all.jsonl`, `screen2-all.jsonl`) and this manifest.
- Not in git: `jobs/` (468 MB; every trial's agent log, session and trajectory), archived on the run
  host as `archive/jobs-2026-12-08.tar.zst` (73,365,846 bytes, sha256
  `a9f376183c9eacabc499306c694f67811ec687fe752acf73db95fe93fdecfe9a`, 23,428 entries, token-free). The
  archive holds the jobs up to `screen2-bare-1`; later jobs are not in it. The 4.5 GB of indexes and
  the 1.4 GB bundle are rebuilt from the SHAs and scripts above.

## Known deviations and limits

- `screen2-bare-1` ran on Claude Code 2.1.339, the other jobs on 2.1.337. It only selected the band;
  the arms of the second set are pinned to 2.1.337, as the first set's were.
- The index build is not in any arm's cost.
- Indexes built before the skipped-chunk check hold the damage of one host suspend (2026-12-06 19:55
  to 07:32): rebuilt, and `prebuild_index.sh` now refuses an index with `last_sync_skipped_count` != 0.
- The full arm started 1 h 36 min after the other two and ran partly alone on the host.
- One index (`ironclaw-3735`) was built at bundle `1b134bc2c` on 2026-12-07 11:18 (local) before the
  screen chose it; its `last_sync_skipped_count` is 0.
