---
kind: entry
status: open
title: Should a codescout write leave search metadata that the agent writes for the next reader?
codescout: unverified
created: 2026-12-13
entry_kind: question
layer: disclosure
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/pages guide, list_artifacts
status_since: 2026-12-13
surface: guide
---

**Valid:** dated 2026-12-13

**Quote:** "Give every new page a <meta name=\"claude:search\" content=\"...\"> right after its <title>: two to four plain sentences … and other names for it … Every edit of the page's HTML … also … corrects what it made untrue".

**Pattern:** the writer adds synonyms for the searcher, and every edit keeps them true. Search quality is owed at write time, not only at index time.

**codescout:** unverified. A box entry has a title and a body only; whether `search_by_description` would gain from writer-supplied synonyms is not measured.
