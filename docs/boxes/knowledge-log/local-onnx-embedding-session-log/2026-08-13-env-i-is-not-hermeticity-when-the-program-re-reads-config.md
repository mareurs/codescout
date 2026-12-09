---
kind: entry
status: fixed
title: '`env -i` is not hermeticity when the program re-reads config from disk'
closed: 2026-08-13
created: 2026-08-13
entry_kind: finding
status_since: 2026-08-13
archived: 2026-11-28
---

## F-7 — `env -i` is not hermeticity when the program re-reads config from disk

**Observed:** 2026-08-13, first end-to-end probe of the local ONNX path against the
release binary.

**When:** Verifying that a `local-dir:` model actually embeds offline. The run was
launched under `env -i` with only `HOME`, `PATH`, and three explicit `CODESCOUT_*`
variables, and was believed hermetic on that basis.

**Expected:** configuration limited to what the command line passed.

**Got (scouted reality):** `main.rs` calls `load_startup_env`
(`src/config/global.rs:118-154`), which reads `~/.config/codescout/.env` **from disk** —
on this host a symlink to the repo's own `.env.amd`. Dotenv precedence is "already-set
wins, unset keys are filled", so the url I had scrubbed was silently restored, and
`build_embedder` then discarded my `local-dir:` model in its favour. The run exited **0**
and reported `added=5` — indistinguishable from success. The only tell was the stored
`vec0` width: `FLOAT[768]`, the remote model's, from weights that were never loaded.

**Probable cause:** treating a process-level env scrub as equivalent to configuration
isolation. `tests/cli_artifact.rs:18-24` already documents the correct escape
(`CODESCOUT_ENV_FILE` pointed at a nonexistent path) — the knowledge existed in the repo
and was not consulted before trusting the result.

**Workaround / fix:** `CODESCOUT_ENV_FILE=<nonexistent>` makes `load_startup_env` a
no-op. With it, the same command logged `local weights: descended into the sole snapshot
directory`, built `FLOAT[384]`, and stored 5 rows in 38 ms with no network.

**Severity:** high — not because of lost time (minutes) but because the failure mode was
a **confident wrong conclusion**. Had the dimension not been checked, this session would
have reported "local ONNX path verified end-to-end" on the strength of a run that never
loaded the weights. It is the reconnaissance substrate rule (read what world the tool
read, not just its verdict) failing in the one place it was most needed.

**Status:** fixed-verified — and it paid for itself: chasing the wrong dimension is what
surfaced the real defect, now `docs/issues/2026-08-13-url-silently-overrides-local-dir-model.md`,
fixed at `38e0980b`.

**Index row:** | F-7 | 2026-08-13 | high | verification | fixed-verified | `env -i` is not hermeticity — the program re-read a dotenv from disk and a url nobody typed won |
