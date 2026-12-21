---
kind: entry
status: in-force
title: '`cargo test` Fails From Native `Bash` But Passes Via `run_command` — Export `CODESCOUT_EMBEDDER_URL`'
anchors:
- src/tools/memory/tests.rs sha256:307dc4f999fc9aada55e20d54cf0a6416df43d3f631a58008d28f4d40430f949
- docs/issues/archive/2026-08-27-cargo-test-fails-from-bash-passes-via-run-command.md sha256:bf5d2587b997e770353e528b7046f0f370e86145f8aa576f36286c183aa59afd
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 in-force confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-11-27 in-force confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-02-21
status_since: 2026-12-21
---

RESOLVED 2026-08-28. Root cause: stale `CODESCOUT_EMBED_MODEL=all-minilm` / `CODESCOUT_EMBED_URL=…:48080/v1` in the `settings.json` `env` of the `-sdd` and `-kat` profiles. `~/.claude` was already correct.

Symptom: `cargo test` from native `Bash` failed `tools::memory::tests::write_and_read_roundtrip` with `semantic anchor creation failed: dense embed connect failed: http://127.0.0.1:48080/v1/embeddings`. Nothing listens on 48080; the dense embedder is `codescout-dense-amd` on 48081. Via `run_command` the suite passed. Since 2026-08-27 a warning no longer fails the test (`src/tools/memory/tests.rs`).

Cause:
- `settings.json` -> `env` feeds Claude Code and its native `Bash` children; `.claude.json` -> `.mcpServers.<server>.env` feeds the MCP server and its `run_command` children.
- The first carried the stale pair, the second the correct `CodeRankEmbed` / `…:48081/v1`. Both names are `apply_embed_overrides` inputs (`src/config/project.rs`) at highest precedence.
- Not the cause: `load_startup_env()` and `~/.config/codescout/.env`. Do not re-propose it.
- The symptom is profile-scoped.

Fix: the stale vars were deleted from `~/.claude-sdd/settings.json` and `~/.claude-kat/settings.json` (backups `*.bak-20260827`); no profile's `settings.json` sets the stale `CODESCOUT_EMBED_URL` or `CODESCOUT_EMBED_MODEL` (checked 2026-11-28). `~/.claude/settings.json` sets `CODESCOUT_EMBEDDER_URL=http://127.0.0.1:48081`, `CODESCOUT_EMBEDDER_PROTOCOL`, `CODESCOUT_EMBEDDER_MODEL_NAME` and `CODESCOUT_SPARSE_EMBEDDER_URL`; the other four profiles set no embed variable. Write-up: `docs/issues/archive/2026-08-27-cargo-test-fails-from-bash-passes-via-run-command.md`.

Also installed: `~/.cargo/config.toml` carries an `[env]` fallback (`force = false`, an explicit value still overrides):

```toml
[env]
CODESCOUT_EMBEDDER_URL = { value = "http://127.0.0.1:48081", force = false }
```
- It is deliberately NOT in the repo's `.cargo/config.toml`, which is tracked, carries the `cargo rb` alias, `sccache` and the mold linker, and is used by `.github/workflows/ci.yml` and `scripts/build-windows.sh`. A missing cargo `include` target fails hard (`exit 101`; unverified).
- Without the block: `export CODESCOUT_EMBEDDER_URL=http://127.0.0.1:48081`, or `set -a; . ~/.config/codescout/.env; set +a`.
- A suspect result from native `Bash`: run `env | grep -i EMBED` in that shell first.

Lessons:
- At a divergence, diff values, not names.
- Bisect additively from a known-good base (`env -i HOME=… PATH=… bash -lc …` passes; add variables back until it breaks). One-at-a-time elimination gives a false negative with two independently sufficient causes.

Related facts:
- `usage.db` records only codescout MCP calls, so native `Bash` work is invisible to `/analyze-usage` and `pika_observations`.
- `run_command` allows a foreground `cargo test 2>&1 | grep X`. It reports the FILTER's `exit_code` (the producer's is `producer_exit_code`) and keeps the producer's stream, up to 4 MiB, as `unfiltered_output`. A background pipe, or one the capture cannot splice into, is still refused by IL-3.

CONCLUDED 2026-09-20, re-checked 2026-11-28: native `Bash`, `Write` and `Edit` are blocked by the PreToolUse hook `hooks/pre-tool-guard.mjs` of codescout-companion, which answers with `permissionDecision: deny` and a redirect to the codescout tool. The `permissions.deny` of the five profiles (`~/.claude`, `~/.claude-sdd`, `~/.claude-kat`, `~/.claude-stef`, `~/.claude-albert`) holds only `NotebookEdit`, `ListAgents` and `ScheduleWakeup`. Verdict: `docs/trackers/archive/shell-gating-session-log.md` § Promotion status; hook inventory: `docs/architecture/companion-plugin.md`. Eval data showing Opus better with native `Bash` is not grounds to reopen the verdict.

## Reaffirmed

2026-11-27: 2026-11-28: checked at the bytes. The test holds: write_and_read_roundtrip in src/tools/memory/tests.rs asserts the status only, so a warning from an unreachable embedder does not fail it, and the freshness-metadata commit (5e2766cef) did not change that. apply_embed_overrides exists (src/config/project.rs:878), and ~/.cargo/config.toml still carries the [env] fallback for CODESCOUT_EMBEDDER_URL. Two statements were out of date and are corrected: ~/.claude/settings.json now sets the correct CODESCOUT_EMBEDDER_* variables (URL http://127.0.0.1:48081) while the other four profiles set none, and the block of native Bash, Write and Edit comes from the pre-tool-guard hook, not from permissions.deny. Not re-run: the failing cargo test itself.

2026-12-21: Checked src/tools/memory/tests.rs: write_and_read_roundtrip still asserts on status only so a warning from an unreachable embedder does not fail the test.
