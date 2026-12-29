---
kind: entry
status: dropped
title: A near-miss old_string is applied as a merge of the agent's change onto the file's text, and is measured in shadow before it writes
closed: 2026-12-29
confidence: low
created: 2026-12-17
entry_kind: proposal
log:
- '2026-12-17 proposed created codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-29 proposed -> dropped codescout:11524cc6-514a-433f-9da3-1e332885a596'
source: 'session 45436b46, 2026-12-17: analysis of quality/bugs 2026-12-16-edit-file-edit-stale-match-310-failures-in-158-sessions-1-8'
status_since: 2026-12-29
---

**Decision:** `edit_file` may apply an edit whose `old_string` differs from one unique window of the file by at most two small edits, but only as a merge of the agent's change (old_string to new_string) onto the file's own text. Where a slip touches the text the agent changes, the agent's change wins. A window that is not unique, or that has another line count, stays a refusal. The answer says in one line what was understood (IRON LAW F: lenient, and say what you understood). The tier writes nothing until a shadow run shows that it would have produced what the agent wrote on its retry.

**Scope:** The content match of `edit_file`, single and batch `edits[]`. Not covered: parameter shapes (the accepted ADR `2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and`), `edit_code`, the markdown heading grammar, and whitespace, escape or line-ending differences (the existing ladder tiers).

**Unanchored:** a proposal. The write tier has no code. Step 1, the hint, is built: `differing_characters_line` names the differing characters in the refusal, and `nearest_window_hint` finds the window (a blank line of `old_string` does not score, a tie goes to the closest text, and when no line is equal a near miss is searched by characters: one line by its closest fragment, several lines as trimmed text, within a work budget of 5 million cells; unbounded, 20 000 near-identical lines took 22 to 52 seconds in a debug build). The code the write tier would extend: `src/tools/edit_file/mod.rs#nearest_window_hint` and `recover_batch_edit` (the ladder of the batch path; each tier needs a unique match, and the batch is refused when `parse_error_introduced` reports a new syntax error).

**Context:** Decided as a proposal 2026-12-17.
- 313 `edit_stale_match` rows in 30 days. After the batch recovery of `6c372e063` (indentation) the open part is a retry that changed the text: 167 rows beyond whitespace, 148 testable against git (`copied_text.py`, attached to the stale-match bug).
- Of the 148, 37 are at least 0.9 similar to the text the retry matched, and 35 of them differ by one or two small edits (a missing `(` or backtick, `mut `, `//!` for `///`, `\n` for `\\n`). 61 share part of the text, 50 are largely other text. No invented text was proven: the agent rebuilt the text from memory with small errors, or changed its mind.
- A simulation of the merge on the 37 (`near_miss_merge.py` and `near_miss_merge.out`, attached to the stale-match bug; the retry's matched text stands in for the file text): a strict 3-way merge is clean in 20 and conflicts in 17 because a slip touches the text the agent was changing; 18 of the 20 keep the line count. Against the `new_string` of the retry, the strict merge matches 11 of 14 rows at ratio 0.95 or more. The three heuristics of rules 3 and 4 raise that to 20 of 27 rows. Of the 7 others, 4 are rows where the retry rewrote the agent's text (read by hand), and 3 are misses: escape level together with a text change, indentation inside string literals, and a typo of the file that the merge kept. Window uniqueness was checked only against the last commit.
- At ratio 0.95 or more there are 27 rows in 30 days, about 0.16% of 16,886 `edit_file` calls; the heuristics resolve 20 of them (0.12%). Each is one retry, a full inference round trip. The refusal already prints the nearest content: 238 of 275 recoveries came without a `read_file`.
- This is the first tier whose match class is "similar", not "the same apart from whitespace, escapes or line endings". The ADR above says the boundary "must stay deterministic or 'save a call' becomes 'silently do the wrong thing'".

**The rules, in order**
1. The exact, escape, quote, CRLF and whitespace tiers fail first.
2. Take the best window with the same line count as `old_string`. Its character ratio must be at least 0.95, and the second-best window must be clearly worse. Otherwise refuse as ambiguous: a sibling block that differs by one identifier is the case this protects against.
3. Compute the changes (old_string to new_string) and the slips (old_string to the window). Apply both; where a slip touches or overlaps a change, the change wins (H1).
4. Adapt the new text when every slip says the same thing: a same-length swap in a line's opening marker (`//!` for `///`) is applied to the lines the agent added (H2); a change in the length of backslash runs is applied to the runs of `new_string` (H3).
5. Splice the merge result. If it adds a syntax error (`parse_error_introduced`), write nothing.
6. Answer with the existing `recovered` shape: `applied_via: "near match: 1 character differs (line 14)"`, and say that the file's text was kept for the slip.

**Alternatives considered:**
- Do nothing. The hint works; the cost is one retry per near miss.
- Name the differing characters in the refusal (an intra-line diff of the nearest window). No write risk; saves no round trip. Recommended in any case, and independent of this proposal.
- Replace the window with `new_string`. Rejected: it writes the agent's slip into lines it did not mean to change.
- Apply at ratio 0.9 or more without a merge. Rejected: it cannot tell a slip from the choice of a sibling block.

**Consequences:** Now easier: about 20 fewer retries in 30 days; one shared helper for the single and batch paths. Now harder: a fuzzy rule on a write path with a silent failure mode that the syntax gate cannot catch (a wrong sibling block that is valid code, or mixed comment markers in one block: row 376736 before H2); this ADR boundary and the prompt surfaces (`src/prompts/README.md`) change in the same commit.

**Change scenarios absorbed:** An agent rebuilds `old_string` from memory with a missing character (rows 358811, 371996, 375889 of the stale-match bug). A new kind of slip changes only the ratio threshold.

**Rollout, shadow first.** The shadow run is a replay over what `usage.db` already records, with no new column and no new file. A refused `edit_file` call is stored with its `input_json` (`old_string`, `new_string`) and its `error_msg`, and `error_msg` carries the text of the nearest window of the file: 203 of 203 such rows of 30 days hold the whole window, and the longest message is 1679 characters. `near_miss_replay.py` (attached to the stale-match bug) merges the agent's change onto that window with H1 to H3 and compares the result with what the agent wrote on the retry. Only the hint of step 1 stores the window of a one-line slip, so the first valid rows come after the release that carries it: today 4 rows qualify and none is comparable, because the 82 one-line refusals of the 30 days carry no window. Compare only the rows where the retry's `old_string` is the window text and its `new_string` is at least 0.85 similar to the first one (a rewrite is no test of the merge). Enable the tier only if the heuristics agree in at least 95% of at least 30 comparable rows. On the git-based simulation they agree in 20 of 27 rows (74%), and in 20 of 23 (87%) when the 4 rewrites are left out, so the gate is not met yet; the 3 misses are the work to do first.

**Revisit-when:** An applied near match is shown to be the wrong place, or the shadow run agrees in less than 95% of rows, or the count of clean near misses after the next release falls below about 10 in 30 days (then the gain no longer pays for the rule).

**Evidence:** `quality/bugs` entry `2026-12-16-edit-file-edit-stale-match-310-failures-in-158-sessions-1-8` (section "Follow-up tests of 2026-12-16", attachments `stale_retry_failing_edit.py`, `copied_text.py`, `near_miss_merge.py` and `near_miss_replay.py`); the batch recovery `2026-12-16-edit-file-batch-edits-matches-exactly-only-none-of-the`.

**Confidence basis:** Medium on the merge design and the numbers (one simulation, one 30-day window, `difflib` character spans). Low on net value: the gain is small (about 20 retries in 30 days) and the failure is silent, but each refusal costs the agent a full round trip, and IRON LAW F says to resolve what a heuristic can read. That is why the heuristics are measured before they write, and why the first step is the shadow run.

## Closed

The operator's decision, given through a delegate on 2026-12-29: the write tier is not built. Step 1, the hint that names the differing characters, is built and stays.
