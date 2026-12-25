---
kind: entry
status: promoted
title: Should a codescout write leave search metadata that the agent writes for the next reader?
closed: 2026-12-24
codescout: partial
created: 2026-12-13
entry_kind: question
layer: disclosure
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-24 open -> promoted codescout:c659121b-e67e-423d-8549-9ff0ae95ca91'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/pages guide, list_artifacts
status_since: 2026-12-24
surface: guide
---

**Valid:** dated 2026-12-13

**Quote:** "Give every new page a <meta name=\"claude:search\" content=\"...\"> right after its <title>: two to four plain sentences … and other names for it … Every edit of the page's HTML … also … corrects what it made untrue".

**Pattern:** the writer adds synonyms for the searcher, and every edit keeps them true. Search quality is owed at write time, not only at index time.

**codescout:** partial. A box entry can carry frontmatter `tags`, and the librarian index keeps them for filters (`src/librarian/filter.rs:815`, `{"tags": {"contains": …}}`; `src/librarian/classify.rs:22` adds rule tags at index time). Nothing asks the writer for synonyms, and a grep found no code that puts tags into the embedded chunks. Whether synonyms would help `search_by_description` is not measured.

## Closed

**Promoted to:** [[2026-12-24-does-a-short-search-description-make-a-box-entry-findable-by]]
