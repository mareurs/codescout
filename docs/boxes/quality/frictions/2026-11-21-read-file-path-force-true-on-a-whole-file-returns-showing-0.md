---
kind: entry
status: fixed-verified
title: '`read_file(path, force=true)` on a whole file returns `showing 0 of N — Outline only`: 26 such results inside the unrecovered windows of 3 days'
closed: 2026-12-19
created: 2026-11-21
entry_kind: friction
friction_kind: param-confusion
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-12-19 inbox -> fixed-verified codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: low
status_since: 2026-12-19
tool: read_file
---

**Measured 2026-11-21, session 150acfa9 (deep audit). Corpus and script: see `2026-11-21-106-of-254-unrecovered-failure-windows-in-3-days-start-with`.**

**Count:** `grep -c 'Outline only'` over the three window files gives 14 + 9 + 3 = 26 result lines. These are results inside windows only; an outline result in a session with no failed call near it is not counted, so the true number is higher.

**One case read in the transcript (session 71d13fb6, 2026-11-19 17:26:34 to 17:26:41 UTC):**

1. `read_file(path="…/2026-11-19-artifact-identity-plan-e4c1-expand-keys-and-cli.md", force=true)` returned `150 lines (Markdown) … showing 0 of 150 — Outline only — no file content included. … force=true had no effect on this read: it bypasses the symbol-overlap refusal on a line range, not the size budget, so the file was still summarised. Pass start_line/end_line together with force=true to read a range inline.`
2. `start_line=10, end_line=150, force=true`: content, cut by the budget.
3. `start_line=48, end_line=150, force=true`: content, cut again.
4. `start_line=85, end_line=150, force=true`: the rest.

So a 150-line plan cost 4 calls, and the first one returned no content.

**Why agents send it:** `force=true` is what the neighbouring refusals teach. The IL1 refusal says `Pass force=true`, and three Haiku miners report that agents answer a blocked native `Read` with `cs.read_file force=true` (their words: "then cs.read_file with force=true", F-01, F-02, F-03). The agent carries the flag to a whole-file read, where it means nothing.

**What is good and must stay:** the outline text says exactly why `force` did nothing and what to pass. The three miners called it a missing hint only because the digest clipped the text; the full text has the hint.

**Which admission rule:** a parameter that the call accepts and that has no effect in this mode; the agent then pages with overlapping ranges.

**Wanted, one of:** (a) `force=true` with no range on a file under some size (a plan, a brief, a diff of a few hundred lines) returns the first page of content with the `Next:` line, in place of an outline; (b) the redirect of the native `Read` gate shows the range form for a file it can measure (`read_file(path, start_line=1, end_line=…)`), so the first call already reads.

**Not measured:** how many of the 26 are markdown and how many are `.diff` files; one miner reports diffs of 238 to 675 lines with an outline and a 173-line diff with content (F-02, its estimate).

## Now

Verified on 2026-12-10 against the same 150-line Markdown plan from the report. The installed binary still advertised `start_line=N, end_line=M`. The build from this checkout advertises `read_file(path="@file_…", start_line=1, end_line=150)` while preserving the outline, the buffer handle and the `force=true` explanation.

Following that call and each emitted `Next` over MCP returned lines 1–47, 48–86, 87–140 and 141–150. Their contents matched the original in order. A one-line overflow advertised `start_line=1, end_line=1`. The regression tests cover source outlines and distinguish the whole-file route from TOML omitted-key ranges.

The fix is commit `259ae9be0206f7d2f27fb228077b0d39bde5a464` with stable patch-id `3b861a8c4adf1d1365f77a3f359b43e53f4fc8db`. `./scripts/gate.sh --check` passed. This is a local replay of the hint and pagination. Post-release frequency has yet to be measured.

## Closed

Verified live 2026-12-20: read_file(path=docs/RELEASE.md, force=true) on a 483-line markdown file returns the outline and says 'force=true had no effect on this read', and names the exact next call read_file(path="@file_...", start_line=1, end_line=483). Wanted option (b) of this entry holds. Fix 259ae9be0 is in the running build (87eabbbfa).
