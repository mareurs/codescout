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
