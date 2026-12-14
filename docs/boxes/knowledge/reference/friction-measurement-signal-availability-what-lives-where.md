---
kind: entry
status: in-force
title: 'Friction Measurement: Signal availability — what lives where'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

- **`thinking` blocks are empty**: 0 of 4,906 carry text (Opus-5/Sonnet-5 emit an encrypted
  `signature` only; only `claude-sonnet-4-6` emits plaintext). Do not build on them.
- **`is_error` is bimodal**: absent on codescout `RecoverableError`s *by design*
  (`RecoverableError → isError:false`), present on 100% of hook denials. A transcript-level
  error scan cannot see codescout's largest error population — count from `usage.db.outcome`.
- **Narration self-reports work**: first-person error admissions (`I was wrong`, `I blurred`,
  `misread`) 12 hits at 100% precision; self-correction verbs 39 at 100%. Guessed families are
  the weak ones — `actually` 337 hits at ~25%, `wait` fired **once** in 4,180 blocks.
- **User corrections do not text-match**: 67 keyword hits over 154 user entries, **0 genuine**
  (all synthetic wrappers). Only 3 real across 4 large sessions. The agent is the better
  instrument for this class.
- **Transcript joins**: `sessionId` == `cc_session_id` always, but subagents live in
  `projects/<enc>/<sid>/subagents/agent-*.jsonl` (291 files across 3 profiles here) — top-level
  counting undercounts by up to 47%. 3 of 22 sessions have no transcript at all. `2c518eb6`
  exists in two profiles, the shorter copy stale — prefer the longest.
- **`promptId`** is the turn key (0/126 contiguity violations) but is **not resume-stable**;
  `cc_session_id` is the durable one. Compaction summaries and task-notifications mint fresh
  `promptId`s (system-triggered pseudo-turns).
- **Turn/token axes are transcript-only by construction** — codescout sees one
  `call_content()`; `promptId` is never sent to the server and tokens live in the API response.
- **Box verb and `codescout py` runs are rows of `usage.db`** (from 2026-11-21): `call:box`
  (`input_json` `{"key","verb","args"}`) for every box verb run, script verbs included, and
  `call:py` (`{"script","args"}`) for a script run by hand; the `py` a box starts writes none.
  `error_msg` is `exit code N: <reason>`, the reason at most 400 characters (a `NOT DONE` line
  of stdout, else the last three non-empty stderr lines joined with ` | `; a `call:py` row has
  no stdout tail, so the `NOT DONE` rule is for box rows); each argument is cut at 1,000
  characters. Blind spots: no `usage.db` means no row, and an old run has none; a refusal
  printed on stdout with exit 0 is a success row; a failed commit step after a verb that
  exited 0 is `exit code 1: not committed: <what the step said>`; a `check` that reports
  findings (exit 1) is a success row; the family of a row is guessed from the reason text. The
  readers named in the probe entries (`codescout box quality/probes list`) leave `call:` rows out, but `measure_buffer_misuse.py`,
  `measure/join.py` and `probe_entry_read_grain.py` do not.
  Read them with `codescout box frictions recent`; `codescout box quality/probes list` holds the full list.

**Part of:** [[friction-measurement-instruments-measured-rates-and-what-not]]
