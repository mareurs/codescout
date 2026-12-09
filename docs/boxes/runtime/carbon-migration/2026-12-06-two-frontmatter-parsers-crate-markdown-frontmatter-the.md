---
kind: entry
status: done
title: 'Two frontmatter parsers: crate::markdown::frontmatter (the section-edit engine) and crate::librarian::frontmatter (boxes, librarian)'
closed: 2026-12-07
created: 2026-12-06
entry_kind: residual
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-07 open -> done codescout:932ac8e9-8d09-4045-a04b-882f544e2e6a'
status_since: 2026-12-07
---

**What happened or what I chose:** Step 2 of the leaf-module moves (`5922ec9ce`) moved the private `tools/markdown/frontmatter.rs` to `src/markdown/frontmatter.rs`. Only the section-edit engine uses it (`apply_frontmatter_mutation`). The box CLI and the librarian parse frontmatter with a second module, `crate::librarian::frontmatter` (for example `src/cli/boxes/templates.rs:21`, `src/cli/boxes/promote.rs:354`).

**Why it matters later:** Two parsers for one format break the IRON LAW rule "one model and one method per job", and they can disagree on the same file. Not checked: whether the two accept the same inputs. Before a merge, compare them on the frontmatter of the repository's box entries and the edge cases of their tests; a merge belongs in `crate::markdown` once it no longer needs anything from `librarian`.

**Resolved 2026-12-07:**
- **Corpus comparison:** checked all `3,209` markdown files across `docs/boxes/**/*.md` and `docs/issues/**/*.md` (`3,205` with frontmatter); framing differences between `markdown::frontmatter::extract_frontmatter` and `librarian::frontmatter::parse`: **`0`**.
- **Layering check:** `src/librarian/frontmatter.rs` had `0` `crate::` imports (only `anyhow`, `serde`, `serde_json`, `serde_yml`).
- **Unified under `crate::markdown::frontmatter`:** moved `src/librarian/frontmatter.rs` -> `src/markdown/frontmatter/mod.rs` and `src/markdown/frontmatter.rs` -> `src/markdown/frontmatter/flat_edit.rs`; extracted one shared byte-slice delimiter framer `scan_frontmatter` used by `parse`, `replace_body`, and `flat_edit::extract_frontmatter` (fixing CRLF preservation in `flat_edit::splice_back` as well); removed `crate::librarian::frontmatter` (no re-export) and updated all 59 callers across `src/` (also removing `map -> librarian` and `memory -> librarian` frontmatter edges).
- **Verified:** `cargo test --lib -- markdown::frontmatter:: tools::markdown::tests::frontmatter_` (`82 passed; 0 failed`, including `every_tracked_issue_file_parses_with_the_catalog_reader`, `typed_parse_and_flat_edit_agree_on_every_framing_case`, and `flat_edit_splice_back_preserves_crlf_and_eof_without_newline`), `rustfmt --edition 2021 --check`, `cargo clippy --lib --tests -- -D warnings`, `cargo clippy --no-default-features --lib -- -D warnings`.
