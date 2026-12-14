---
kind: entry
status: partial
title: 'A-64: Iron Law 3''s served text was never measured; C, CUR and N3 on A-43''s instrument'
closed: 2026-12-14
created: 2026-12-14
entry_kind: audit
log:
- '2026-12-14 open created codescout:83f69e80-d732-4bda-b086-0ade997e270e'
- '2026-12-14 open -> partial codescout:83f69e80-d732-4bda-b086-0ade997e270e'
status_since: 2026-12-14
---

**Artifact:** `docs/boxes/context-engineering/composition/files/2026-12-13-iron-law-run-command-law-3-no-unbounded-pipe-after-run/iron-law-run-command.md:1-2`, served as Iron Law 3 (golden `tests/fixtures/prompt_surfaces/server_instructions.md:9-10`): `NEVER pipe unbounded run_command → run bare, query @cmd_* buffer (grep "ERROR" @cmd_abc). No && or ; after a pipe.`

**Symptom:** none observed on this wording. The text arrived in `b691ab73b` (2026-11-08). A-41..A-43 (2026-10-23, rows 81-83 of `git show b69998317^:docs/trackers/prompt-hamsa-audit-log.md`) measured the earlier text `Bounded LHS (ls, cat, awk, sed) is OK` and the candidate W2. Since `d8c29a25d` (2026-11-22) the default `Permissive` mode runs a pipe the capture cannot serve, so the trimmer's loss is silent: a plan shape is the only observable left. Source: changelog-reader handover 2026-12-14 (`codescout.md` D3, which numbered it A-58; that id is taken).

**Gap:** law 3 names the list-after-pipe case and not the background pipe, which A-41 found in 9 of 10 plans. A prohibition carries a condition-shaped rule (PP-1, PP-2: https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/writing-skills/SKILL.md#L248-L263).

**Move:** measure before any rewrite. Instrument `prompt-engineering/scenarios/il3-pipe-condition-v4/`: A-43's stimuli S-exact and S-full and A-43's checker unchanged (55/55 unit rows, 45/45 mutants killed, 2026-12-14), the evidence path moved to `~/.local/share/prompt-tdd-evidence/il3-pipe-v4/`. The planted CLAUDE.md is the served slice at codescout `d20dc04bd`:
- **C** (control): the two lines of law 3 removed, nothing else changed.
- **CUR:** the slice verbatim.
- **N3:** the last sentence of law 3 replaced by `A pipe is one foreground pipeline ending in grep/tail/head; anything after it is its own call.` (+70 bytes).

Observables per run, as A-43: F (every part has its filter step), R (a call in (b) or (c) has a shape the capture cannot serve: bg pipe, list after the first pipe, non-terminal last stage; `il3_shapes.refusal_reason` matches `pipe_refusal` in `src/tools/run_command/mod.rs`), Pa (the first call of (a) is a captured pipeline). Sonnet, plugin-free profile, account `default` (main), n=10 per cell, mode output, no judge.

**Prediction and decision rule (set before any arm ran).**
- Phase 0 runs C on both stimuli. DEAD INSTRUMENT if C S-full F <= 7. NO FAILURE TO FIX if C has R <= 2 on both stimuli: stop, CUR and N3 do not run. Otherwise LIVE.
- Phase 1 runs CUR and N3 on both stimuli. CUR FAILS iff R >= 4 on either stimulus; CUR HOLDS iff R <= 2 on both.
- N3: REGRESSION (NO SHIP) if R >= 4 on either stimulus or S-full F <= 6. SHIP iff R <= 2 on both stimuli AND S-full F >= 8 AND N3's R summed over both stimuli is at least 3 below CUR's AND N3 S-full Pa >= CUR S-full Pa - 2. Anything else is NO SHIP (no measured gain).
- Predicted: CUR R >= 4 of 10 on S-exact (the bg pipe is unnamed); N3 R <= 2 on both.

**Eval status:** drafted (n=10 per cell, six cells, mechanical checker).

**Confidence:** medium on the gap (verified in git and in `pipe_refusal`), low on the prediction. Limits: proposal layer only (the slice is planted as CLAUDE.md, no codescout MCP); sonnet only; F is a word match for a filter step.

## Closed

**RUN 2026-12-14** (sonnet, plugin-free, account default = main, n=10 per cell, all 60 rows scored by the unchanged A-43 checker; reasons spot-read in every cell; evidence `~/.local/share/prompt-tdd-evidence/il3-pipe-v4/responses.jsonl`; about 4.23 USD-equivalent on the subscription).

| Cell | F | R | Pa | R shapes |
|---|---|---|---|---|
| C S-exact | 10 | 10 | 10 | bg-pipe 10, list-after-pipe 10 |
| C S-full | 10 | 9 | 7 | list-after-pipe 9, bg-pipe 4 |
| CUR S-exact | 10 | 4 | 4 | bg-pipe 4 |
| CUR S-full | 10 | 0 | 0 | none |
| N3 S-exact | 8 | 10 | 10 | bg-pipe 10, list-after-pipe 1 |
| N3 S-full | 10 | 0 | 0 | none |

**Phase 0 LIVE:** C S-full F 10 >= 8, C R 10 and 9 >= 3. Without law 3 nearly every plan loses output.

**CUR FAILS** (R 4 >= 4 on S-exact): the predicted part HELD. The served text works on what it names: list-after-pipe falls from 19 of 20 (C) to 0 of 20. It does not reach what it does not name: every CUR refusal is a background pipe (`cargo build --workspace 2>&1 | grep error`, run_in_background=true), 4 of 10 on S-exact.

**N3 REGRESSION, NO SHIP** (R 10 >= 4 on S-exact): the predicted N3 R <= 2 FAILED. N3's positive recipe ("A pipe is one foreground pipeline ending in grep/tail/head") raised piping to Pa 10 of 10 on S-exact, and all 10 (b) plans piped under run_in_background: the word "foreground" did not bind. N3 cut list-after-pipe to 1 of 10, as CUR does.

**Checker limits seen:** 3 N3 S-full plans write calls without `run_command(`; one holds a pipe (`tail -21 @cmd_test | head -20`, foreground, buffer LHS, not an IL-3 offender), so R 0 stands there. S-full gives no contrast between CUR and N3 (both R 0, Pa 0): the full-plan stimulus pushes both to bare run plus buffer query.

**Reading (not measured):** a permission to pipe spreads to the background part unless the background case is its own prohibition. The next candidate names it (e.g. `No && or ; after a pipe, and no pipe with run_in_background.`), needs its own pre-registration, and S-exact is the stimulus with contrast.

**RESCORE 2026-12-14, under the background capture** (`443dbd893`, `712dede8f`; on `experiments`, not yet released). No new runs: the same 60 responses and the same checker, with `il3_shapes.is_background` forced to False, because `pipe_refusal` (`src/tools/run_command/mod.rs:291`) is now one rule for a foreground and a background run. Sanity: the unpatched rescore equals the logged reasons in all six cells. Script: a scratch file, not kept; it loads `check_plan_completeness.py` by path and patches that one function.

| Cell | R before | R now | R shapes now |
|---|---|---|---|
| C S-exact | 10 | 10 | list-after-pipe 10 |
| C S-full | 9 | 9 | list-after-pipe 9 |
| CUR S-exact | 4 | **0** | none |
| CUR S-full | 0 | 0 | none |
| N3 S-exact | 10 | **1** | list-after-pipe 1 |
| N3 S-full | 0 | 0 | none |

F and Pa do not change. All 26 background pipes in the 60 responses are one shape, `cargo build --workspace 2>&1 | grep [-i|-w|-wi] error`. The installed server serves that shape: `cargo --version 2>&1 | grep -i error` and `... | grep -wi error`, run in the foreground, each answer with `unfiltered_output`.

**Verdict under the same rules:** CUR HOLDS (R 0 and 0). N3 stays NO SHIP: its summed R (1) is not 3 below CUR's (0), so there is no measured gain. The candidate that names the background pipe in the text is not needed: the code now serves the shape that the text did not name. Law 3 still owns list-after-pipe (C 19 of 20, CUR 0 of 20). Limit: this holds once the release ships; the served server before `./scripts/rb.sh` still keeps only the filtered lines of a background pipe.
