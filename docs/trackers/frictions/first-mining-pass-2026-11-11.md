---
kind: tracker
status: active
title: "Frictions — the first mining pass, 2026-11-11"
tags:
  - frictions
  - usage-stats
  - mining-pass
---

# Frictions — the first mining pass, 2026-11-11

This tracker holds the record of the first mining pass behind the friction ledger ([the frictions ledger](../../boxes/quality/frictions/readme.md)). This file has no entry prefix, so you can edit it directly. Add a dated section when a pass is repeated.

**Method.** Three Sonnet investigators (transcripts, `usage.db` adoption, a code and LSP-capability audit) and ten Haiku miners, one per slice of `usage.db`: `replace`, other `edit_code`, `edit_file`, `read_file`, `run_command`, search tools, `doc`/`memory`/`create_file`, LSP tools with `lsp_events`, hint follow-through, refactor sequences. Instruments: `scripts/friction-probe.py` and direct SQL, read-only. Corpus: 117,391 calls from 2026-10-12 to 2026-11-10 UTC, 462 sessions. Transcripts: 1,487 files from 4 profiles, 2026-09-19 to 2026-11-10.

**What the lead re-verified before writing.** `edit_code.rs:239` against the three target-aware call sites; the `references.rs:493` warning text and `corruption_verdict`; the `cs-hint` artifact (sampled rows); counts for [[quality-frictions:FR-5]] to [[quality-frictions:FR-9]] and [[quality-frictions:FR-15]]; `timed_out` rows. Everything else is the miners' count and says so in its detail file.

**Corrections made during the pass.** Error rows with a `— hint:` text are about 3,065 of 3,924 (78%), not 2,360. The "about 360 success rows with a `cs-hint`" figure counts echoed file content, not advisories ([[quality-frictions:FR-3]]).

**Against the starting hypotheses.**

- *Rename is missing.* It is not: `edit_code(action="rename")` ran 57 times with 0 errors (104 times in transcripts). The two-step `replace` then `rename` shows up in 8 sessions and agents recover. Real gaps are in rename's reach (no dry-run, no `at_line`, resource operations dropped), which are capability gaps and not frictions.
- *`replace` and refactors hide friction.* `replace` refusals are 6.1% of 1,779 calls and mostly healthy. The one defect is [[quality-frictions:FR-13]]. Refactor sequences show 59 route-arounds after a failed `edit_code` (26% of failures), 923 verification re-reads ([[quality-frictions:FR-10]]) and 7 renames followed by a failing build or test.
- *The complex LSP tools are rarely used.* True ([[quality-frictions:FR-4]]), and cost and trust look like stronger drivers than awareness.
- *Agents reach for LSP operations codescout lacks.* Not found in the transcripts: no complaint and no hallucinated LSP tool name. The nearest finds are a hallucinated `glob` tool (11 calls, 4 sessions) and tools that disappear when a project has no LSP. The corpus is the codescout repo itself, so it under-represents outside agents.

**Capability audit.** The code-level LSP audit (what the client wires, what each server offers, rename's limits, candidate features with sizes) is in `docs/research/2026-11-11-lsp-capability-audit.md`. It is supply, not demand: no friction entry rests on it.


**Measurements.** The statistics behind these entries (latency, `grep`, `rg` and `git grep`, the git library) are in [statistics.md](statistics.md). The analyst reports are in `docs/research/2026-11-11-usage-stats-*.md`.
