---
kind: collection
title: frictions
commit: new-entries
entry_kinds:
- friction
fields:
  severity:
    type: enum
    values:
    - low
    - med
    - high
  friction_kind:
    type: enum
    values:
    - wrong-guidance
    - misleading-output
    - gate-too-strict
    - gate-too-loose
    - param-confusion
    - missing-capability
    - silent-failure
    - discoverability
    - hint-ineffective
    - latency
    - other
  tool:
    type: scalar
  fr:
    type: scalar
  session:
    type: scalar
hot_cap: 12
initial_status: inbox
key_style: dated
stale_after: 30d
statuses:
  inbox: open
  open: open
  fixing: open
  fixed-verified: terminal
  wontfix: terminal
  not-a-friction: terminal
  duplicate: terminal
---

The frictions of codescout: measured places where an agent loses calls, work or trust to a tool. Each entry cites its evidence file and the bug file when the friction is also a defect.

## What counts as a friction

**Count is not friction.** A gate that fires and is obeyed on the very next call is healthy
teaching (`2026-08-15-tool-usage-investigation:TU-7`). Admit an entry only when at least one of
these holds, and say which one in the entry:

- the agent repeats the same call after an error (immediate repeat);
- the agent needs three or more calls to recover, or never recovers;
- the agent routes around the tool, for example with `run_command` sed, cat or grep;
- the error text is wrong, misleading, or gives no corrective hint;
- the call succeeded but the output misled (a false zero, a hollow or truncated result);
- the agent passes a parameter the tool does not declare;
- the tool refuses something it should allow, or two tools disagree about the same write;
- latency makes agents retry or give up.

Healthy high-volume gates are listed in the section **Healthy — not frictions**, so nobody
re-litigates them.

## Vocabularies

**Kind:** `wrong-guidance` · `misleading-output` · `gate-too-strict` · `gate-too-loose` ·
`param-confusion` · `missing-capability` · `silent-failure` · `discoverability` ·
`hint-ineffective` · `latency` · `other`.

**Status:** `open` (measured, not yet fixed) · `fixing` (a fix is in flight, name the branch) ·
`fixed-verified` (fix shipped and a re-measurement shows the flatline) · `wontfix` (decision
recorded in the entry) · `not-a-friction` (re-measurement showed healthy recovery).

**Severity** (anchored on recovery cost, not on volume): `low` — recovers in one call;
`med` — needs two or more calls, or routes around the tool; `high` — silent wrong result,
lost work, or no recovery.

## Rules for entries

1. **Evidence or nothing.** Every number names the SQL (or script) that produced it, the window
   in UTC, and the corpus. `usage.db` records MCP calls only. `input_json` is empty on about 19%
   of rows and `output_json` on about 37% (mostly parent-session rows), so every rate is partial.
2. **Cite the recovery.** For each entry, sample at least five rows and say what the next calls
   were: fixed on the next call, needed two or more calls, routed around, abandoned.
3. **A friction that is also a defect gets a bug file** in `docs/issues/` (`CLAUDE.md` § Bug
   Tracking). The entry cites the bug file and the bug file cites the entry.
4. **A fix cites its entry** in the commit message and sets `status: fixed-verified` only after
   a re-measurement. The re-measurement uses `scripts/friction-probe.py` and the commit SHA
   (`codescout_sha` is a column of `tool_calls`).
5. **Language:** English.

## First mining pass — 2026-11-11

**Method.** Three Sonnet investigators (transcripts, `usage.db` adoption, a code and LSP-capability audit) and ten Haiku miners, one per slice of `usage.db`: `replace`, other `edit_code`, `edit_file`, `read_file`, `run_command`, search tools, `doc`/`memory`/`create_file`, LSP tools with `lsp_events`, hint follow-through, refactor sequences. Instruments: `scripts/friction-probe.py` and direct SQL, read-only. Corpus: 117,391 calls from 2026-10-12 to 2026-11-10 UTC, 462 sessions. Transcripts: 1,487 files from 4 profiles, 2026-09-19 to 2026-11-10.

**What the lead re-verified before writing.** `edit_code.rs:239` against the three target-aware call sites; the `references.rs:493` warning text and `corruption_verdict`; the `cs-hint` artifact (sampled rows); counts for [[frictions:FR-5]] to [[frictions:FR-9]] and [[frictions:FR-15]]; `timed_out` rows. Everything else is the miners' count and says so in its detail file.

**Corrections made during the pass.** Error rows with a `— hint:` text are about 3,065 of 3,924 (78%), not 2,360. The "about 360 success rows with a `cs-hint`" figure counts echoed file content, not advisories ([[frictions:FR-3]]).

**Against the starting hypotheses.**

- *Rename is missing.* It is not: `edit_code(action="rename")` ran 57 times with 0 errors (104 times in transcripts). The two-step `replace` then `rename` shows up in 8 sessions and agents recover. Real gaps are in rename's reach (no dry-run, no `at_line`, resource operations dropped), which are capability gaps and not frictions.
- *`replace` and refactors hide friction.* `replace` refusals are 6.1% of 1,779 calls and mostly healthy. The one defect is [[frictions:FR-13]]. Refactor sequences show 59 route-arounds after a failed `edit_code` (26% of failures), 923 verification re-reads ([[frictions:FR-10]]) and 7 renames followed by a failing build or test.
- *The complex LSP tools are rarely used.* True ([[frictions:FR-4]]), and cost and trust look like stronger drivers than awareness.
- *Agents reach for LSP operations codescout lacks.* Not found in the transcripts: no complaint and no hallucinated LSP tool name. The nearest finds are a hallucinated `glob` tool (11 calls, 4 sessions) and tools that disappear when a project has no LSP. The corpus is the codescout repo itself, so it under-represents outside agents.

**Capability audit.** The code-level LSP audit (what the client wires, what each server offers, rename's limits, candidate features with sizes) is in `docs/research/2026-11-11-lsp-capability-audit.md`. It is supply, not demand: no friction entry rests on it.


**Measurements.** The statistics behind these entries (latency, `grep`, `rg` and `git grep`, the git library) are in [statistics.md](../../frictions/statistics.md). The analyst reports are in `docs/research/2026-11-11-usage-stats-*.md`.

## Healthy — not frictions

These gates fire often and the agent recovers on the next call. Do not rank them by count (`2026-08-15-tool-usage-investigation:TU-7`). Counts are from `usage.db`, 2026-10-12 to 2026-11-10 UTC, re-counted where marked in the entry's detail file.

| Gate or family | Rows | Evidence that it teaches |
|---|---|---|
| `il2_structural_edit` (`edit_file` refuses a new `fn`/`def` body) | 255, 83 sessions | Next call: `edit_code` success 80, `edit_file` success 93, repeat error 16 |
| `replace_would_rename` (`edit_code` replace cannot rename) | 41, 25 sessions | The message names `edit_code(action="rename")`; 21 of 41 renamed, then replaced, within 3 calls |
| `shrink_guard_blocked` | 31 to 39 | 18 of 31 forced the replace within 3 calls and the success carries a warning. In the 3 cases checked the re-read that the hint asks for was skipped (idea: show the lost lines in the refusal; hypothesis) |
| `il1_read_overlaps_symbol` | 354 | 55% got the content in one call. The residue is [[frictions:FR-9]] |
| `il3_pipe_to_trimmer` | 719, 125 sessions | Next call was a successful `run_command` in 598 (83%); `git log --oneline | head` is the commonest false alarm |
| `read_file_overflow_threshold` | 156 | 55 narrowed the next read |
| `create_file` `target_already_exists` | 36 | 34 recovered on the next call |
| `doc(update)` `missing_required_param` (`body_edits` without heading or action) | 88 | 75 recovered on the next call |
| `write_blocked_read_only` | 4 | Each recovered in one call with `workspace=`; the agent did not carry the lesson to its next call |
| `@bg_N.err` suffix refused | 8 | The bare handle is used on the next call |
| `grep` `invalid_regex` (look-around) | 9 | The error names the cause; 8 of 9 next calls are `grep` |
| `grep` and `symbols` overflow | 467 and 836 | Agents re-run with a narrower scope more often than they query the `@tool` buffer (176 against 31 for `grep`). The narrowing hint works as designed; the buffer is a low-salience affordance |

## Watchlist — single observations and unproven cases

Not admitted as entries, because the evidence is one sequence, a sample, or cannot yet tell a defect from a healthy case. Promote an item when a re-measurement meets the rules above.

| Item | Tool | Evidence | Why it waits |
|---|---|---|---|
| Bare `0 matches` from `grep` | `grep` | 443 rows with no scope named; next call the same `grep` 196, `run_command` 140 | ADR 2026-08-27 clause 2: a trustworthy negative must stay quiet. The data cannot tell a true zero from a false one. Admit only with a proven false zero. |
| `write_scope_denied` on `edit_code` while `edit_file` on the same path succeeded | `edit_code` | 13 rows, 9 sessions; row 296252 against row 296251, 0.5 s apart | No scope-guard difference found in the call sites; whether row 296251 wrote the file is unverified (see [[frictions:FR-6]]). |
| `memory` has no section-edit action | `memory` | 1 sequence, 6 calls for one edit (rows 294827 to 294839) | One sequence. |
| `memory` section miss has no did-you-mean | `memory` | 50 rows, 30 sessions; 44 recovered on the next call | Recovers in one call. |
| `doc(create)` in a temp-rooted workspace | `doc` | 18 rows, 6 sessions; 5 refusals in 3 s in one session (rows 226850 to 226856); the hint names `CODESCOUT_ALLOW_TEMP_WORKSPACE=1`, which an agent cannot set mid-session | Inputs are empty, so the intent is unknown. The gate protects the shared catalog. |
| `doc` unknown id returns `outcome=error` with no hint | `doc` | 7 rows (row 229158) | Small; placeholder ids. |
| `cwd_escapes_root` against `cd` inside the command | `run_command` | 20 rows; row 290879 moved the path into `cd` and ran | Sampled only. |
| `references` on a directory path says "unsupported language" with no hint | `references` | 1 row (229882) | One row. |
| `workspace(action="post_compact")` | `workspace` | 3 rows; the guide documents `post_compact=true`, the agent passed it as the action | Small. |
| `symbol_not_found` did-you-mean drops the `tests/` prefix | `edit_code` | 1 row sampled (204001) | One row. |
| `at_line` misses on `remove` | `edit_code` | 5 rows (for example 192677) | May be the open bug `docs/issues/2026-11-10-symbols-stale-ranges-after-source-formatting.md`; unverified. |
| `call_graph` "disk I/O error" | `call_graph` | 3 rows under `/tmp/codescout-*` roots | Cause unknown; related mitigated bug of 2026-11-02. |
| Language-server start failures that agents rarely see | `lsp_events` | kotlin expired build 423, java disconnect 347, rust mux lock 107, kotlin mux lock 142 | Known bugs (see [[frictions:FR-3]]); no agent-side friction measured because `lsp_events` has no `session_id`. |
| `force=true` after a shrink refusal without the re-read | `edit_code`, `create_file` | 25 forced after a refusal; 3 verified with no re-read | Content restoration cannot be checked in `usage.db`. |

## Template for new entries

**Observed:** what happened, in one or two sentences: the tool, the call, the result, and what you expected instead.

**Query:** the SQL or script that produced each number (rule 1 of "Rules for entries"). An `inbox` entry may leave this label and the next three out. `codescout box frictions promote` refuses until all four are present.

**Window:** the UTC period of the data.

**Corpus:** which rows, and how many. `usage.db` records MCP calls only, so every rate is partial.

**Recovery sample:** at least five rows, and what the next calls were (rule 2 of "Rules for entries"): fixed on the next call, needed two or more calls, routed around, or abandoned. One `- ` line per row, at least five lines:

- row <id>: <what the next calls were>
