---
kind: entry
status: in-force
title: 'Promoting the background-job: What was changed (2026-11-10)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- codescout `22cc87a0f`: `src/tools/run_command/inner.rs` start hint now reads "Started; outcome not yet observed. If the codescout-companion hook is active, end your turn: a wake message arrives when the job ends. Otherwise read the job with run_command("tail -50 @bg_N") — that response carries this job's state." The old hint said only "Read output with run_command(tail -50 ...)". Same commit: one Phase 0 bullet in `src/prompts/guides/project-activation-bootstrap.md`. A longer first bullet put the cold emission 232 B over its ceiling (`a_cold_p50_session_stays_under_the_committed_cold_emission_byte_ceiling`), so the bullet is about 130 B.
- claude-plugins `c607dcd` (main): one line in the CODESCOUT RULES block of `codescout-companion/hooks/subagent-guidance.mjs`: no wake reaches a subagent, so run a long task in the foreground with `timeout_secs`. Hooks load from the repo working tree (claude-plugins CLAUDE.md), so this was live on the authoring machine without a version bump. Other profiles and machines need a release: the pre-push guard refuses content without one, so `release.sh codescout-companion patch` shipped it as 1.21.2 (`0ed760d`, pushed 2026-11-10, all four profiles at 1.21.2).
- Four profile files `~/.claude*/CLAUDE.md`: the Iron Rule "Long Tasks — Activate a Monitor" became "Long Tasks — Use the Wake Hook, Do Not Poll". These files are not in any repo.
- Live check after the rebuild (`/mcp`, same day): the new hint text and the bootstrap bullet both arrived, and a trivial background job woke the session after 4 s.
- Pushed 2026-11-10: claude-plugins `main` e5f2548..0ed760d; codescout `experiments` aa0b13520..034e4783f, by sha, with the operator's ack for 4 peer authors (three had no live session). Two later commits from live peers (`e153d0bd`, `8610f685`) stayed local.

**Part of:** [[promoting-the-background-job-wake-hook-and-how-to-measure-it]]
