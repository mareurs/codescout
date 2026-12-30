---
kind: entry
status: open
title: 'A-69: remove Iron Laws 4 and 5 from the served slice for a measured trial; restore them if the field shows a regression'
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-15
---

**Artifact:** Iron Laws 4 and 5 of the served `server_instructions` slice: `4. \`read_file\` on markdown → heading-addressed (force=true raw).` and `5. \`edit_file\` on markdown → heading+action (managed → doc).` Their composition fragments are `iron-law-markdown-read` and `iron-law-markdown-edit` (closed `dropped`; their text files are deleted). Text change: the commit titled `prompts: laws 4 and 5 leave the served server_instructions (A-69, temporary)`, 2026-12-15, branch `chore/law45-lean`. Merged to `experiments`: not yet. Released: not yet.

**Operator request (2026-12-15):** "taie legile 4 si 5 in forma A-68", after the field measure below. The list under `## Iron Laws` now holds laws 2, 3 and 6; the IL-n labels in code keep their numbers. -132 bytes of 1,161 (the slice after A-68).

**Why these laws, and what is not shown.** A-39 (open since 2026-09-09) records that these laws replace a structural guarantee: `read_markdown` and `edit_markdown` were folded into `read_file` and `edit_file`, and A-39 never closed. No proposal-layer arm can test them: a plain agent has no codescout `read_file` to misuse, so a control arm would measure another behaviour. This row therefore rests on the field alone and has NO no-text control; per the A-56 rule it is a reversible trial, not a finding. With the laws present the agents follow them rarely: heading reads are 10.8% of markdown `read_file` calls, heading edits 5.0% of `edit_file` calls; the tool takes the other forms, and a bare read answers with a heading map.

**Risks, stated before the trial:**
- Agents may open whole markdown files with `force=true` or a wide range, which costs context. The probe does not see the size of a read.
- A-1 (law 1, `held`) showed that removing a guide's pointer can change the route; this trial does not rule that out for markdown.
- A-68 ships in the same release window; both change the prompt in the same direction, so a drop in read quality cannot be assigned to one of them. State this at the verdict.

**Instrument:** `scripts/probe_law45_field_use.py`, main-session transcripts of this repository, all profiles, calls deduplicated by `tool_use` id. It prints markdown `read_file` routes (heading, bare, range, force), `edit_file` routes (heading, old_string, edits[]) and native `Read` or `Edit` of `.md`.

**Baseline (before the change), 2026-11-27 to 2026-12-14:** 472 main sessions; 547 markdown reads and 656 markdown edits. Reads: heading 10.8%, bare 23.8%, range 32.9%, force 32.5%. Edits: heading 5.0%, old_string 61.1%, edits[] 33.8%. Native `Read` or `Edit` of `.md`: 247 calls, 31% of (native + `read_file`) reads. Sub-windows of 6, 6 and 5 days: force 25.7%, 50.9%, 30.2%; heading read 10.8%, 14.7%, 8.2%.

**Prediction:** no regression. Heading reads stay near 10%, and `force` reads stay in the baseline range. The only gain claimed is the 132 bytes.

**Pre-registered rule (fixed before the change ships).** Window: from the release date that carries the text change, at least 14 days and at least 100 markdown `read_file` calls. Run the probe on that window.
- RESTORE (revert the fragments, the source segments and the golden) iff `read force` share is 55% or more (above the top sub-window of the baseline) or native `Read` of `.md` is 45% or more of markdown reads (native + `read_file`).
- Otherwise HOLDS: laws 4 and 5 stay out and the 132 bytes stay saved.
- The `heading` shares and the edit routes are reported with no verdict.
- Limits: the sessions are those of the people who build codescout; shares swing between 6-day windows (force: 26% to 51%); a model change in the window confounds the result; the probe does not see the size of a read.

**Note 2026-12-15 (marker, A-70 and A-71).** The operator ran `rb.sh` by hand at 07:26 local (05:26 UTC): `~/.cargo/bin/codescout` is `a42b425bf` and serves the prompt without laws 4 and 5. A local build, not a public release; a session opened before 07:26 keeps the old prompt. Start the probe at `--since 2026-12-16`; rule unchanged (14 days, 100 markdown reads): first verdict 2026-12-30 or later.
A-70 and A-71 (real MCP, sonnet, native tools disallowed) found no measurable cost: on the whole-file stimulus (s4, `guide.md`, 50 KB) both arms read 12.7 to 13.8 KB on average, none 20 KB or more (B = 0 of 10 each, not informative); on the edit stimulus (s3) 20 of 20 edits used `old_string`, 0 of 20 used the heading, with law 5 present or absent. The cost of removing law 4 on a larger file or one with no headings is still not measured.

## Field reading 2026-12-31: not enough reads for the rule, no verdict yet

Run: `python3 -I scripts/probe_law45_field_use.py --since 2026-12-16`, probe of `53a31a0a2` and its follow-up, calls from 2026-12-16 to 2026-12-30 UTC (15 days).

**Verdict: neither HOLDS nor RESTORE yet.** The pre-registered window needs at least 14 days and at least 100 markdown `read_file` calls. It has the days but not the calls: 82 in the main checkout, 93 with the linked worktrees. Both shares are below their lines today, but the rule does not speak before the count.

| | main checkout | linked worktrees | both |
|---|---|---|---|
| sessions with a tool call | 39 | 65 | 104 |
| markdown `read_file` calls | 82 | 11 | 93 |
| `read heading` | 6 (7.3%) | 0 | 6 (6.5%) |
| `read bare` | 21 (25.6%) | 0 | 21 (22.6%) |
| `read range` | 29 (35.4%) | 3 (27.3%) | 32 (34.4%) |
| `read force` (RESTORE at 55%) | 26 (31.7%) | 8 (72.7%) | 34 (36.6%) |
| native `Read` / (native `Read` + `read_file`) (RESTORE at 45%) | 43: 34.4% | 1: 8.3% | 44: 32.1% |
| native `Edit` | 0 | 0 | 0 |
| markdown `edit_file` calls | 92 | 10 | 102 |
| `edit heading` | 12 (13.0%) | 3 (30.0%) | 15 (14.7%) |
| `edit old_string` | 46 (50.0%) | 2 (20.0%) | 48 (47.1%) |
| `edit edits[]` | 34 (37.0%) | 5 (50.0%) | 39 (38.2%) |
| `edit insert` (outside the edit shares) | 38 | 0 | 38 |

**The instrument.** The same script gives the baseline as registered for 2026-11-27 to 2026-12-14 (472 sessions, 547 reads, 656 edits, every `read_file` and `edit_file` share, `native` 247 = 31.1%). On the new window its main-checkout numbers equal those of the script before `53a31a0a2`. The script now also prints `edit insert` (176 calls in the baseline), outside the three edit shares, which therefore stay as registered. In the baseline, `native` is 231 `Read` and 16 `Edit`, so the exact `native Read` share there is 29.7%. The baseline window has no linked-worktree session in the transcripts, so the other two columns have nothing to compare with.

**Which column the rule reads.** The main checkout: the baseline and the instrument of the registration read only that folder. The other columns are reported beside it.

**Markdown is mostly read through the shell (measured after the fact, no part of the rule).** With the reader logic of `scripts/probe_law1_field_use.py` on `.md` files, counted per command segment: 1,317 shell reads in the baseline window (main checkout), and 806 main plus 393 worktree in the new one. So `read_file` is a thin tail of markdown reading, and a RESTORE or HOLDS from it says little about how agents read markdown.

**Confounds.**
- A-68 shipped in the same release window, and both changed the prompt in the same direction (stated here as `Risks` asks). A-68 measured a fall in `symbols` and law 1 was restored on 2026-12-30 (`ec7a0dc9f`).
- The rule names a model change as a confound, and one happened: A-68 records 5.5 and 5.6 sessions in the window, the worktree sessions all on 5.6. It also records that in auto mode the harness tells agents to read with `cat`, `head` or `sed -n`.
- A-70 and A-71 (controlled, real MCP) found no measurable cost on their two stimuli.

**Next step.** Run the same command again and apply the rule when the main-checkout column has at least 100 markdown `read_file` calls (about 4 days at the present rate of 5 to 6 a day).
