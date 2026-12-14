---
kind: entry
status: open
title: 'A-65: Iron Law 1 carries an exemption clause that code already made true; restate it as a routing line'
created: 2026-12-14
entry_kind: audit
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Artifact:** `docs/boxes/context-engineering/composition/files/2026-12-13-iron-law-full-read-the-iron-laws-heading-and-law-1-no-full/iron-law-full-read.md:3-5`, served as Iron Law 1: `Line-range read_file is right for imports/glue (never cat/sed/awk).`

**Symptom:** none observed on the new text. A-25 (arm A, 10/10 planned the refused range read) predates `f4d04ddac` (2026-11-26, "a source range read returns the range; IL-1 no longer refuses"), after which the server serves any source range. The exemption now understates the tool, and "(never cat/sed/awk)" is a prohibition nested inside an exemption (PP-2: https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/writing-skills/SKILL.md, "Exemption clauses don't scope"). Source: changelog-reader handover 2026-12-14 (`codescout.md` D4, which numbered it A-59; that id is taken).

**Gap:** a form mismatch, not a missing fact. A-25 showed that an informational clause did not bind.

**Move:** state it as a routing line on its own line after the NEVER clause: `Imports, glue, any line range → read_file(path, start_line, end_line) in place of cat/sed/awk.` (+30 characters). The guard `il1_does_not_carry_the_refuted_overlap_clause` (`src/prompts/mod.rs:5835`) bans "overlaps a symbol" and "force=true"; the rewrite uses neither. Edit the composition fragment, then `reaffirm` it.

**Prediction:** no change in symbols-first adoption versus the current text. This is a no-regression row; a gain is not claimed. The il1 checker scores the refused shape, which no longer exists, so a test needs a new predicate (`cat`, `sed` or `awk` through `run_command`, or a `read_file` of source with no range).

**Eval status:** absent. No arm has run. The no-guidance control comes first; if the control does not fail on the new predicate, stop and keep the text.

**Confidence:** medium-low.
