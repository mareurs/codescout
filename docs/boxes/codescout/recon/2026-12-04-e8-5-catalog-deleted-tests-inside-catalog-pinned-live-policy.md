---
kind: entry
status: open
title: 'e8-5-catalog-deleted: tests inside catalog/ pinned live policy through a catalog-only wrapper'
created: 2026-12-04
entry_kind: win
log:
- '2026-12-04 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-04
---

**What happened:** Ruling B lets every test inside `src/librarian/catalog/` die with the module. Mapping each catalog test to the LIVE functions it reached (grep of `crate::` uses inside catalog/, then each live function's other test callers) showed two groups that pinned live code only from inside catalog/: the nine prefix-uniqueness tests of `catalog/augmentation.rs` (they drove the live `text/entry_section.rs` `prefix_owners_among` + `refuse_taken_prefixes_among`, run by doc(create)/doc(update)/rekey_prefix, through the `#[cfg(test)]` wrapper `refuse_taken_prefixes`; `create.rs` tests say "whose own tests pin the policy" and pinned only the wiring), and four `catalog/dual_write.rs` tests of `text/twin_write.rs` `entry_text` (mark is max(mark,num); write_mark=false; no-frontmatter refusal).

**What I did:** ported both groups to the live modules before deleting (E8-5 T4 commit 2350f5ae9), then deleted catalog/ (e6b8d3df1).

**Worth keeping:** a "tests go with the module" ruling is safe only after checking, per test, whether its subject is defined in the module or merely called from it; a `#[cfg(test)]` wrapper in a doomed module is the tell. Without the scout the prefix-owner policy (archived owner, external_prefix, F/W exemption, uncitable prefixes, backslash spelling, per-repository scope) would have had no unit test left.
