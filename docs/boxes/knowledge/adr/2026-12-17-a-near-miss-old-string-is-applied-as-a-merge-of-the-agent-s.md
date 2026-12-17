---
kind: entry
status: proposed
title: A near-miss old_string is applied as a merge of the agent's change onto the file's text, and is measured in shadow before it writes
confidence: low
created: 2026-12-17
entry_kind: proposal
log:
- '2026-12-17 proposed created codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
revisit_by: 2027-01-16
source: 'session 45436b46, 2026-12-17: analysis of quality/bugs 2026-12-16-edit-file-edit-stale-match-310-failures-in-158-sessions-1-8'
status_since: 2026-12-17
---

**Decision:** `edit_file` may apply an edit whose `old_string` differs from one unique window of the file by at most two small edits, but only as a merge of the agent's change (old_string to new_string) onto the file's own text; a merge conflict stays a refusal. The tier writes nothing until a shadow run shows that it would have produced what the agent wrote on its retry.

**Scope:** The content match of `edit_file`, single and batch `edits[]`. Not covered: parameter shapes (the accepted ADR `2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and`), `edit_code`, the markdown heading grammar, and whitespace, escape or line-ending differences (the existing ladder tiers).

**Unanchored:** a proposal. No code implements it. The code it would extend: `src/tools/edit_file/mod.rs#nearest_window_hint` (scores a window by the count of lines equal after trimming, no character score) and `recover_batch_edit` (the ladder of the batch path; each tier needs a unique match, and the batch is refused when `parse_error_introduced` reports a new syntax error).

**Context:** Decided as a proposal 2026-12-17.
- 313 `edit_stale_match` rows in 30 days. After the batch recovery of `6c372e063` (indentation) the open part is a retry that changed the text: 167 rows beyond whitespace, 148 testable against git (`copied_text.py`, attached to the stale-match bug).
- Of the 148, 37 differ from the text the retry matched by one or two small edits (a missing `(` or backtick, `mut `, `//!` for `///`, `\n` for `\\n`). 61 share part of the text, 50 are largely other text. No invented text was proven: the agent rebuilt the text from memory with small errors, or changed its mind.
- A simulation of the merge on the 37 (the retry's matched text stands in for the file text): 20 merge cleanly, 17 conflict because a slip touches the text the agent was changing. Window uniqueness was not simulated, so 20 is an upper bound.
- 20 rows in 30 days is about 0.12% of 16,886 `edit_file` calls. Each is one retry, a full inference round trip. The refusal already prints the nearest content: 238 of 275 recoveries came without a `read_file`.
- This is the first tier whose match class is "similar", not "the same apart from whitespace, escapes or line endings". The ADR above says the boundary "must stay deterministic or 'save a call' becomes 'silently do the wrong thing'".

**The rules, in order**
1. The exact, escape, quote, CRLF and whitespace tiers fail first.
2. Take the best window with the same line count as `old_string`. Its character ratio must be at least 0.95, and the second-best window must be clearly worse. Otherwise refuse as ambiguous: a sibling block that differs by one identifier is the case this protects against.
3. Compute the changes (old_string to new_string) and the slips (old_string to the window). If a slip touches or overlaps a change, refuse.
4. Splice the merge result. If it adds a syntax error (`parse_error_introduced`), write nothing.
5. Answer with the existing `recovered` shape: `applied_via: "near match: 1 character differs (line 14)"`, and say that the file's text was kept for the slip.

**Alternatives considered:**
- Do nothing. The hint works; the cost is one retry per near miss.
- Name the differing characters in the refusal (an intra-line diff of the nearest window). No write risk; saves no round trip. Recommended in any case, and independent of this proposal.
- Replace the window with `new_string`. Rejected: it writes the agent's slip into lines it did not mean to change.
- Apply at ratio 0.9 or more without a merge. Rejected: it cannot tell a slip from the choice of a sibling block.

**Consequences:** Now easier: about 20 fewer retries in 30 days; one shared helper for the single and batch paths. Now harder: a fuzzy rule on a write path with a silent failure mode that the syntax gate cannot catch (a wrong sibling block that is valid code); this ADR boundary and the prompt surfaces (`src/prompts/README.md`) change in the same commit.

**Change scenarios absorbed:** An agent rebuilds `old_string` from memory with a missing character (rows 358811, 371996, 375889 of the stale-match bug). A new kind of slip changes only the ratio threshold.

**Rollout, shadow first.** Compute the near match in the refusal path and record "would have applied", writing nothing. After 14 days compare each shadow result with what the agent wrote on the retry. Enable the tier only if they agree in at least 95% of rows. Where the shadow result is recorded is open: no usage column was checked for it.

**Revisit-when:** An applied near match is shown to be the wrong place, or the shadow run agrees in less than 95% of rows, or the count of clean near misses after the next release falls below about 10 in 30 days (then the gain no longer pays for the rule).

**Evidence:** `quality/bugs` entry `2026-12-16-edit-file-edit-stale-match-310-failures-in-158-sessions-1-8` (section "Follow-up tests of 2026-12-16", attachments `stale_retry_failing_edit.py` and `copied_text.py`); the batch recovery `2026-12-16-edit-file-batch-edits-matches-exactly-only-none-of-the`.

**Confidence basis:** Medium on the merge design and the numbers (one simulation, one 30-day window, `difflib` character spans). Low on net value: the gain is small and the failure is silent. That is why the first step is the shadow run.
