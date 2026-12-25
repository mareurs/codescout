---
kind: entry
status: open
title: 'Does a short search description make a box entry findable by other words, and who writes it: the author or the index?'
created: 2026-12-24
entry_kind: experiment
log:
- '2026-12-24 open created codescout:c659121b-e67e-423d-8549-9ff0ae95ca91'
source: operator, 2026-12-24
status_since: 2026-12-24
when: next
---

**Question:** `search_by_description` finds a box entry by its title and rarely by other words. Does a description of two to four sentences, with other names for the subject, embedded as its own chunk, repair that for a whole box? If it does, must the author write it, or does one generated at index time do as well?

**What exists today:** an entry can carry `tags`, which the index uses for filters only; no code was found that puts them into an embedded chunk (read 2026-12-13). Nothing asks a writer for other names.

**First probe (2026-12-24, 15 random live entries, one paraphrase each, embedder CodeRankEmbed):** entries found in the top 5.

| Query and text | Whole index | `path=docs/boxes` |
|---|---|---|
| Exact title, real index | 9 | 12 |
| Paraphrase, real index | 1 | 1 |
| Paraphrase, title as its own chunk (simulated) | 3 | 6 |
| Paraphrase, title and description in one chunk (simulated) | 12 | 13 |
| Paraphrase, description as its own chunk (simulated) | 14 | 14 |

The query prefix that the model recommends changed nothing. Rerun from the root of the checkout: `python3 docs/boxes/knowledge/horizon/files/2026-12-24-does-a-short-search-description-make-a-box-entry-findable-by/probe.py`.

**Blind spots of the probe:**
- The simulated numbers are an upper bound: only these 15 entries had a description, so the other entries did not compete with one.
- One author wrote the paraphrases and avoided the title words on purpose. A real query may hit the title more often.
- One model wrote the descriptions (about 50 words each). Query and description share 2 to 8 words, so part of the gain is plain word overlap.
- The cost of writing a description, and of keeping it true after an edit, was not measured.

**The experiment:**
1. Take real queries: `search_by_description` calls of past sessions whose answer was a box entry. Label the right entry before any variant runs.
2. Give every live entry of one box a description, in a throwaway index, through the real index path.
3. Compare four variants: no description (baseline), a description by the author, a description generated at index time from the title and the body, and a cheap control with no new text (the title plus the first 200 characters of the body as its own chunk).
4. Report the top 5 per variant, the queries that got worse, the words added per entry, and the index time.

**Decision rule, fixed now:** build nothing unless a variant finds clearly more of the real queries than the cheap control. If the generated description is about as good as the author's, no writer owes one. If only the author's works, the words it costs per entry go to the operator before any rule.

**What would show it wrong:** the baseline already finds most of the real queries, because agents ask with the words of the title.

**Promoted from:** [[2026-12-13-should-a-codescout-write-leave-search-metadata-that-the]]
