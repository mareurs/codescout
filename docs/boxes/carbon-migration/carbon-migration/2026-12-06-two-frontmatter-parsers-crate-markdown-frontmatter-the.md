---
kind: entry
status: open
title: 'Two frontmatter parsers: crate::markdown::frontmatter (the section-edit engine) and crate::librarian::frontmatter (boxes, librarian)'
created: 2026-12-06
entry_kind: residual
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
status_since: 2026-12-06
---

**What happened or what I chose:** Step 2 of the leaf-module moves (`5922ec9ce`) moved the private `tools/markdown/frontmatter.rs` to `src/markdown/frontmatter.rs`. Only the section-edit engine uses it (`apply_frontmatter_mutation`). The box CLI and the librarian parse frontmatter with a second module, `crate::librarian::frontmatter` (for example `src/cli/boxes/templates.rs:21`, `src/cli/boxes/promote.rs:354`).

**Why it matters later:** Two parsers for one format break the IRON LAW rule "one model and one method per job", and they can disagree on the same file. Not checked: whether the two accept the same inputs. Before a merge, compare them on the frontmatter of the repository's box entries and the edge cases of their tests; a merge belongs in `crate::markdown` once it no longer needs anything from `librarian`.
