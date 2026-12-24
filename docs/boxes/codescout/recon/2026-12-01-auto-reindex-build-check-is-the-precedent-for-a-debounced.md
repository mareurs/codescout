---
kind: entry
status: done
title: 'auto-reindex: build_check is the precedent for a debounced task on mark_file_dirty_for; copy its shape, not its leading-edge debounce'
closed: 2026-12-24
created: 2026-12-01
entry_kind: win
log:
- '2026-12-01 open created codescout:anonymous'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Before writing the auto-reindex trigger I read `src/agent/build_check.rs`, the one existing debounced background task hung on `Agent::mark_file_dirty_for` (via `note_source_write_for`). Facts read there: the kill switch is an env var (`DISABLE_ENV = "CODESCOUT_NO_BUILD_CHECK"`, read once in `BuildCheckEnv::from_env`); the decision is a pure function (`decide_start`, `debounce_elapsed`) tested without a tool; the debounce is leading-edge (`may_start` is false for 1500 ms after `last_started`), and a refused write sets `pending`, which `drain_pending` replays only when a running check finishes.

**Counterfactual:** My plan said a config key (`[index]` section) and a trailing 5 s timer. Without the scout I would have put the switch in `project.toml`, where the config is cached per session (`CONFIG_IS_CACHED_REMEDY`), and I would have copied the leading-edge debounce, which leaves the last edit of a burst unsynced when no check is running to drain it. The scout moved the switch to an env var (precedent: `CODESCOUT_NO_BUILD_CHECK`) and kept the trailing edge.

**Worth keeping:** A new background task on `mark_file_dirty_for` copies the structure of `build_check` (one `from_env`, pure decision function) but not its leading-edge debounce. Reading suggests `build_check` itself drops a write that lands inside the 1500 ms window after a check that finished early; not reproduced.

## Closed

What it found is a bug entry now, and the copy that it advised has landed.

Evidence: [[2026-12-24-build-check-a-write-inside-the-debounce-window-after-a]]
