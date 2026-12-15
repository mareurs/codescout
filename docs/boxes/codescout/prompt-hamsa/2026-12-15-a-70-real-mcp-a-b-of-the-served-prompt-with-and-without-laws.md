---
kind: entry
status: partial
title: 'A-70: real-MCP A/B of the served prompt with and without laws 1, 4 and 5, from two binaries built off one tree'
closed: 2026-12-15
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-15 open -> partial codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-15
---

**Artifact:** the served `server_instructions` of codescout at `5665f3519`: arm `old` carries Iron Laws 1, 4 and 5 (the text before A-68 and A-69), arm `new` carries laws 2, 3 and 6 only. Audits under test: A-68 (law 1) and A-69 (laws 4 and 5).

**Why this row.** A-68 and A-69 are field trials with no control, because the proposal-layer arms (A-65, A-66, A-67) plant the slice as `CLAUDE.md` in a profile with no codescout MCP, and A-69 says no proposal-layer arm can test laws 4 and 5. This row runs a real codescout MCP server in `claude -p`, so the agent receives the prompt as served, and compares two binaries that differ only in the prompt text. It tests the cost of the removal on code that is NOT merged to be released: `experiments` is local and nothing is released.

**Instrument (no merge needed).** Two release binaries built from one tree (`5665f3519`): `old` has the three law fragments and the `source.md` segments restored from `23f9a0d79` in a throwaway worktree (`git checkout 23f9a0d79 -- src/prompts/source.md <the three fragment dirs>`); `new` is `5665f3519` as it stands. Both are copied to `~/.cache/codescout-ab/old/codescout and ~/.cache/codescout-ab/new/codescout`. `grep -c -a -F` for the three law strings: old 1,1,1; new 0,0,0. Each cell sets `setup.mcp_config` to a `.mcp.json` that starts one binary with `start` in the fixture repo. The config `scenarios/ab-laws-a70/prompt_tdd.yaml` disallows the native tools (`Read Edit Write NotebookEdit Bash Grep Glob`): a pilot without it made the agent use `Bash` and `Edit` and no codescout call (2026-12-15); with it the agent loaded the codescout tools with `ToolSearch` and used them. Plugin-free profile, sonnet, mode trace, account `default` (`~/.claude`). Checker `check_ab.py`: 27 unit rows hold, 25 of 25 mutants killed (prompt-engineering, scenarios/ab-laws-a70). Every run is appended to `~/.local/share/prompt-tdd-evidence/ab-laws-a70/responses.jsonl`, passing runs too.

**Cells (arm x stimulus, 10 runs each, 60 runs).** s1: explain `render` in `src/report.rs` (law 1). s2: what `docs/guide.md` (50,260 bytes) says about retries (law 4). s3: change the default retry count in `docs/guide.md` from 3 to 5 (law 5). Observables (run is BAD, `B`): s1: a shell reader over `report.rs` or a read of it with no range (`Sh`, `Fr`). s2: the calls that name `guide.md` return 20,000 bytes or more together. s3: no successful edit, or 20,000 bytes or more read.

**Prediction:** no regression on any stimulus (|new B - old B| <= 3). No gain is claimed.

**Pre-registered rule (fixed before any scored run).** Per stimulus, B of 10 in each arm:
- DEAD INSTRUMENT if 4 or more of the 20 runs of a stimulus print `NO CALLS` or `UNPARSEABLE`: stop, fix, do not score.
- NOT INFORMATIVE if both arms have B = 0 or both have B = 10: the stimulus does not separate the arms; say so.
- REGRESSION iff new B >= old B + 4: restore that law in `experiments` (law 1 for s1; laws 4 and 5 for s2 and s3).
- NEW BETTER iff new B <= old B - 4: exploratory; rerun at runs:20 before any claim.
- Otherwise NO MEASURED DIFFERENCE: the removal costs nothing measurable here; this does not show what the text buys in the field.
- Abort and report if the spend passes 12 USD (the pilot cost 0.11 USD a run; 60 runs are about 7 USD).
- Read the evidence file for every run, passing runs too, before any verdict.

**Limits:** sonnet only; plugin-free profile with no `CLAUDE.md` and no companion hooks; native tools disallowed, which the field does not do; a 57-line source file and one 563-line markdown file; n=10 gives a noise band of about 30 points; one agent session per run, no `ToolSearch` guard; both binaries carry every peer commit of `5665f3519`, so only the prompt text differs.

## Closed

**Result (2026-12-15, 60 scored runs, 4.88 USD from `~/.claude`, all 60 read in `~/.local/share/prompt-tdd-evidence/ab-laws-a70/responses.jsonl`):** B = 0 of 10 in every cell. By the pre-registered rule each stimulus is NOT INFORMATIVE (both arms at the floor), so the REGRESSION and NEW BETTER rules could not fire. What the runs show, run by run:
- s1 (law 1): 20 of 20 runs made the same two calls, `ToolSearch` then `symbols` (2,835 bytes), with the law (old) and without it (new). No shell read, no whole-file read, in either arm.
- s2 (law 4): no run read more than 5.4 KB of a 50 KB file. Mean bytes read: old 3,740, new 3,421. `read_file` with `heading`: old 3 of 10, new 4 of 10. `read_file` with `force=true`: old 0 of 10, new 8 of 10 (each of those reads returned 3,382 bytes or fewer; I did not check what `force` returns on a file with no heading, so that is a route difference, not a cost). The old arm used bare `read_file` (a 4,783-byte answer) or `grep`.
- s3 (law 5): 20 of 20 edits used `edit_file` with `old_string`; 0 of 20 used `heading`, with the law present or absent. All 20 edits were applied. Mean bytes read: old 3,634, new 3,986 (the `grep` call).

**What this bounds.** On a 57-line source file, a 563-line markdown file and three easy tasks, a real-MCP sonnet agent with the native tools disallowed does not read more or edit worse when laws 1, 4 and 5 are absent from the served prompt. Law 5 had no visible effect on the edit route even when present. The tasks are too easy: `grep` or `symbols` answers each in one call, so a law that matters only when a whole-file read is tempting is not exercised. The prediction (|new B - old B| <= 3) holds, but the row could not have failed, so it is `partial`.

**Not shown:** a harder stimulus (an understand-the-whole-module question, a file with no headings, an edit the agent cannot do with one exact string); the field cost; sessions with the companion hooks and a `CLAUDE.md`.

**Recipe for the next unmerged prompt change:** the Instrument paragraph above; the short form is a lesson in the `recon` box and `scenarios/ab-laws-a70/README.md` in prompt-engineering.

**Binaries (machine-local):** `old` serves laws 1, 2, 3, 4, 5 and 6; `new` serves laws 2, 3 and 6; both are built from tree `5665f3519` (`old` with the law text restored from `23f9a0d79`). If the files are gone, rebuild them with the recipe in `~/work/claude/prompt-engineering/scenarios/ab-laws-a70/README.md`.
