---
kind: entry
status: open
title: 'harness.md head: line 1 defines a word the agent does not use and names an unanchored term; the body is opened in 18 of 520 sessions'
created: 2026-12-20
entry_kind: audit
log:
- '2026-12-20 open created codescout:5b880715-2b52-407d-8ea2-8d8b1de8e94b'
status_since: 2026-12-20
---

**Artifact:** `.codescout/harness.md`. (1) The first paragraph (4 lines, printed by every bare `codescout box`, cap 600 B); at `1235868db` on `experiments`. (2) The five section summaries written on 2026-12-20 in branch `harness-split` (uncommitted when this was filed; they replace 20 KB of rules that now sit verbatim in `docs/conventions/box-harness-reference.md`).

**Symptom:** the file grew to 25 KB and called itself an index that "lists no verbs" while one section held a 4 KB verb paragraph. After the split the question is what the stranger reads in each part, and who reads it.

**Gap (stranger's reading, no run):**
- Line 1, "The harness is everything under `.codescout/` that makes a session ... work: the memories, the system prompt and the key space." It defines a word the next act does not need. "key space" has no anchor for a reader who has not seen `key-space.toml`. It also says the harness is `.codescout/` while line 2 sends the reader to boxes that live in `docs/boxes/`. The act the paragraph exists for is in lines 2 to 3 (`codescout box` routes; `codescout box add` files in `runtime/runtime`).
- Line 4, "Each box in the view says what it takes", points at a list that sits below the eight hot runtime lines, not beside it.
- Summaries: each of the five ends with the same long link although the intro already says "under the same heading". "The files of an entry" keeps a full 665 B paragraph of mechanics while the other four are cut to a pointer. "The core verbs" repeats the 15 names that the `core:` line prints just above the paragraph (kept because `the_harness_names_every_core_verb_and_the_count` pins the sentence).
- Contract missing: none of the summaries names an escape (what to do when the pointer is not enough); `codescout box help <verb>` is the only route and is named once.

**Measured (baseline, 2026-12-20, my run):** 520 transcripts of this repository in the three profiles; 443 mention `harness.md` (the root view prints its name); 18 sessions opened the file with `Read` or `read_file` (67 opens: 57 `read_file`, 10 `Read`; by month 35 in 2026-11, 6 in 2026-12, 26 with no timestamp). Limits: transcripts of people who build codescout; the opens are mostly sessions that edit the box layer; a mention is not a read; a subagent transcript may be counted once per file.

**Move:** cut line 1 of the paragraph (about 140 B). Leave the summaries as they are: at 18 of 520 sessions the body is cheap, so trimming its repeated links buys little.

**Prediction:** no regression. The share of sessions that open `harness.md` stays near 3.5% (18 of 520), the paragraph stays under 600 B and keeps its three pinned phrases, and no gain is claimed beyond the 140 B per root view. Contradicted if, over at least 14 days and 200 transcripts, the opens rise above 7%, or if a session reads the root view and asks what the harness is.

**Eval status:** absent for the cut (no graded set; N=0 for the effect of line 1). Present only for the readership baseline above (n=520 transcripts). The verdict on the cut is unverified.

**Confidence:** medium that line 1 carries no act (it is inspection of the text, not a run); low that cutting it changes any behaviour. The readership numbers are high-confidence as counts and low as a statement about intent.

**Marker 2026-12-20 23:30 UTC (the cut is live):** the cut is in `experiments` at `c688097e6` (fast-forward, not pushed); a bare `codescout box` in this checkout prints the paragraph without line 1 from that commit. The 14-day window runs from there to 2027-01-03, with at least 200 transcripts. Instrument: `files/2026-12-20-harness-md-head-line-1-defines-a-word-the-agent-does-not-use/readers.py` (run it with `python3 -I`; it counts the sessions of the three profiles that opened `.codescout/harness.md`). Baseline: 18 of 520 sessions (3.5%). RESTORE the line iff the share of sessions that open the file passes 7% or a session asks what the harness is after reading the root view; otherwise HOLDS.
**Verified after the merge (2026-12-21):** the merge went in without tests (operator said to merge directly). The 7 targeted tests then ran at `d421d2b8b`, which contains `c688097e6`: 7 passed, 0 failed (`the_harness_names_every_core_verb_and_the_count`, `the_first_paragraph_of_this_repositorys_harness_index_fits_the_root_view_whole`, `no_agent_text_names_the_lifecycle_folders`, `no_advertising_text_names_a_non_public_guide`, `reader_docs_contain_no_retired_call_forms`, `instruction_surfaces_share_no_unlisted_passage`, `shared_passage_problems_reports_a_copy_a_listed_copy_and_a_stale_entry`). The full gate is for the release.

**Scoring caveat (from scratch `5b880715`, 2026-12-21):** Opens of `.codescout/harness.md` were 0 in the 17 days before the audit session; the 3.5% baseline (18 of 520) comes from 2026-11-18 to 2026-12-02 (the box-design period), so the RESTORE rule (>7%) is hard to trigger — score the 2027-01-03 audit with that caveat.
