---
kind: collection
title: Review catches
lifetime: ledger
commit: new-entries
entry_kinds:
- catch
hot_cap: 12
initial_status: pending
key_style: dated
stale_after: 30d
statuses:
  pending: open
  promoted: terminal
  duplicate: terminal
  not-promotable: terminal
template: issues
template_version: 1
---

# Review catches

Defects an external reviewer caught that the author missed. One entry per defect or wrong claim that a reviewer other than the author caught, titled `RC-N: <title>`. The reviewer might be Codex, an Opus review subagent or a human. For each: what the author had built or claimed, how the reviewer found it, what happened, and the lesson in a form that can move to where future work will read it.

## Why it exists

A correction recorded only in a review document, a bug file or a commit message is read once and then forgotten. Authors repeat defects their own context hides (`observer-blindness`; the measurement is `docs/evals/review-model-vs-context-2026-09-24.md`). Here the lessons live in one queryable place, each with a named home and a promotion status. Distributing them is then a filter, not a re-reading of the review documents.

## Boundaries

- A catch the author made themselves is not an entry here. It belongs in a session log (F-N or W-N).
- A defect class goes to `observer-blindness` (OB-N) or `issue-clusters` (IC-N).
- A mechanism built after a lesson lives in the code and its tests. The entry's `Fix` line cites it.
- An entry here cites those ids. It does not replace them.

## Statuses

- `pending`: the lesson waits for its home. `Lesson home` names it.
- `promoted`: the lesson is in its home. The close reason cites it as `<path>@<sha>`.
- `duplicate`: the home already held the lesson in other words.
- `not-promotable`: the lesson cannot move to a home.

## How to distribute a lesson

1. `codescout box review-catches` lists the `pending` entries. Group them by their `Lesson home` line.
2. For each group, open the home and search it for the lesson. It may already be there.
3. Write the lesson in the home's own conventions. For `CLAUDE.md` § *Testing Discipline* that means a measured instance beside the law, not a new law, unless two or more entries share a mechanism that no law states.
4. Close the entry: `codescout box review-catches close <entry> promoted --text "<path>@<sha> § <section>" -`. Use `duplicate` or `not-promotable` where they fit.

## How to add

Run `codescout box review-catches add --title "RC-<n>: <title>" --kind catch --text body -`, with `<n>` one more than the highest `RC-N` in the box, and give the entry template on stdin. `add` refuses an empty body.

## Entry template

**Date:** the day of the review. **Reviewer:** who caught it. **Author:** the commit or session that made the defect.

**Outcome:** `fixed`, `claim-corrected` or `accepted-no-change`. **Fix:** the commit, with its patch-id.

**Bug:** the bug entry, or none. **Cluster:** the `cluster/<slug>` tag, or none.

**Lesson home:** where the lesson belongs, for example `memory:eval-design` or `CLAUDE.md`. **Source:** the review document.

**Missed:** what the author built or claimed, and what it lacked.

**Found by:** how the reviewer found it.

**Lesson:** the rule, in one or two sentences.

## When to open a bug

## How an entry ends
