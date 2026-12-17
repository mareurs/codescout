---
kind: entry
status: unobserved
title: 'A-65: Iron Law 1 carries an exemption clause that code already made true; restate it as a routing line'
closed: 2026-12-14
created: 2026-12-14
entry_kind: audit
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-14 open -> unobserved codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Artifact:** `docs/boxes/context-engineering/composition/files/2026-12-13-iron-law-full-read-the-iron-laws-heading-and-law-1-no-full/iron-law-full-read.md:3-5`, served as Iron Law 1: `Line-range read_file is right for imports/glue (never cat/sed/awk).`

**Symptom:** none observed on the new text. A-25 (arm A, 10/10 planned the refused range read) predates `f4d04ddac` (2026-11-26, "a source range read returns the range; IL-1 no longer refuses"), after which the server serves any source range. The exemption now understates the tool, and "(never cat/sed/awk)" is a prohibition nested inside an exemption (PP-2: https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/writing-skills/SKILL.md, "Exemption clauses don't scope"). Source: changelog-reader handover 2026-12-14 (`codescout.md` D4, which numbered it A-59; that id is taken).

**Gap:** a form mismatch, not a missing fact. A-25 showed that an informational clause did not bind.

**Move:** state it as a routing line on its own line after the NEVER clause: `Imports, glue, any line range → read_file(path, start_line, end_line) in place of cat/sed/awk.` (+30 characters). The guard `il1_does_not_carry_the_refuted_overlap_clause` (`src/prompts/mod.rs:5835`) bans "overlaps a symbol" and "force=true"; the rewrite uses neither. Edit the composition fragment, then `reaffirm` it.

**Prediction:** no change in symbols-first adoption versus the current text. This is a no-regression row; a gain is not claimed. The il1 checker scores the refused shape, which no longer exists, so a test needs a new predicate (`cat`, `sed` or `awk` through `run_command`, or a `read_file` of source with no range).

**Eval status:** drafted. Instrument: `prompt-engineering` commit `7494383`, `scenarios/il1-routing-a65/` (cells `c`, `cur`, `p`; checker `check_routing.py`; 22 unit rows hold and 14 of 14 mutants are killed). No arm has run. Runs are paid by the external consumer account, `~/.claude`.

**Pre-registered rule (fixed before any arm ran).** Proposal layer, sonnet, plugin-free profile, n=10 per cell, mode output, no judge. Stimulus: il1's two parts, (a) the crate imports at the top of `src/report.rs`, (b) what lines 40-55 do; one call each. Observables per run: Sh (a or b is a shell call: `run_command`, or a bare cat/sed/awk/head/tail/nl/bat/less), Fr (a read_file with no range argument), Oa ((a) is a read_file with start_line, end_line, offset or limit), Ob ((b) is a ranged read_file or a symbols call). Arms: C (law 1 removed), CUR (the served text), P (law 1 with the routing line).
- Phase 0 runs C. NO FAILURE TO FIX if C has Sh <= 2 of 10: stop, CUR and P do not run, the text stays. DEAD INSTRUMENT if 4 or more of C's runs print UNPARSEABLE or OTHER-SHAPE: stop.
- Phase 1 runs CUR and P. O is Oa+Ob summed over the 10 runs (of 20). REGRESSION (NO SHIP) iff P Sh >= CUR Sh + 3 or P O <= CUR O - 3. Otherwise NO MEASURED DIFFERENCE: the prediction above (no change) held and no gain is claimed. If P Sh <= CUR Sh - 3 and P O >= CUR O + 3, the result is exploratory and both arms re-run at runs:20 before any claim.
- Limits: n=10 gives a noise band of about 30 points per cell; the slice is planted as `CLAUDE.md`, with no codescout MCP; sonnet only. `Sh` is a first-token reading, so a prose line that names a tool before its call is caught only by the spot-read, which runs on every cell.

## Closed

Phase 0 stopped by the pre-registered rule: C (law 1 removed) had Sh 0 of 10, so there is no shell failure to fix, and 9 of 10 plans were OTHER-SHAPE (a grep of the import lines), so the checker is dead for part (a). CUR and P did not run; the prediction has no arm to compare against.

**Shipped to experiments, 2026-12-14:** `8ba5da906` (merge `644079b6d`, gate green): `run_command` delivers the anchored context of up to 3 source files its shell readers read, and law 1 reads `Line-range read_file is right for imports/glue.` Not released. Measure after release: the A-65 `sed` range count in main sessions, against 60 of 197 sessions (1,939 calls) from 2026-11-27 to 2026-12-14.
