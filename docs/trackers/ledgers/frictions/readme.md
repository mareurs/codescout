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


## Statuses

- `inbox`: one observation, filed with `note`. The verb attached your session's failed calls; nothing is measured yet. It shows in the hot view.
- `open`: promoted with `promote`. It has an `FR-N` and meets the rules above.
- `fixing`: someone works on the fix.
- `fixed-verified`: fixed and re-measured (rule 4). Terminal.
- `wontfix`: decided against; the entry says why. Terminal.
- `not-a-friction`: the measurement shows a healthy case. Terminal.
- `duplicate`: another entry covers it. Close it with `memory(action="close", box="frictions", subject="<its title>", status="duplicate", content="duplicate of <other key>")`, then commit the file by pathspec. Terminal.

## Verbs

- `note`: files one `inbox` entry and attaches the failed calls of your root session from the last 30 minutes. `codescout box frictions note --title "..." --tool grep [--body "..."] [--kind other] [--severity low] [--no-evidence]`, or one JSON object on stdin. It prints the key, the evidence line and up to three entries or bugs that look like the same finding. The box commits the new entry.
- `recent`: shows the failed calls of your session, grouped by tool and family, with the runs of failures that had no success between them and the rows an entry already cites. A failed run of a box verb (a `call:box` row, shown as `<key>/<verb>`) or of a `codescout py` script (a `call:py` row, shown by script) is one of the calls; its row holds `exit code N:` and at most 400 characters of the end of its output. `codescout box frictions recent [--since 'YYYY-MM-DD HH:MM:SS'] [--all-sessions]`. It writes nothing.
- `promote`: moves an `inbox` entry to `open` with the next `FR-N`. `codescout box frictions promote <key>`. It refuses until the body has `**Query:**`, `**Window:**`, `**Corpus:**` and `**Recovery sample:**` with five `- ` lines. It prints the commit to run and does not commit.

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

Single observations, and cases that cannot yet tell a defect from a healthy one, are `inbox` entries of this collection. File one with `codescout box frictions note` (title, tool, and the failed calls of your session are attached). The 14 rows that stood here were moved there on 2026-11-21. `codescout box frictions` lists them in its hot view, and `codescout box frictions recent` shows the failed calls of the last hour. `codescout box frictions promote <key>` moves an entry to `open` with an `FR-N` once it meets the rules above.

## Template for new entries

**Observed:** what happened, in one or two sentences: the tool, the call, the result, and what you expected instead.

**Query:** the SQL or script that produced each number (rule 1 of "Rules for entries"). An `inbox` entry may leave this label and the next three out. `codescout box frictions promote` refuses until all four are present.

**Window:** the UTC period of the data.

**Corpus:** which rows, and how many. `usage.db` records MCP calls only, so every rate is partial.

**Recovery sample:** at least five rows, and what the next calls were (rule 2 of "Rules for entries"): fixed on the next call, needed two or more calls, routed around, or abandoned. One `- ` line per row, at least five lines:

- row <id>: <what the next calls were>
