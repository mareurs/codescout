---
kind: entry
status: done
title: 'e8-5-catalog-deleted: tests inside catalog/ pinned live policy through a catalog-only wrapper'
closed: 2026-12-24
created: 2026-12-04
entry_kind: win
log:
- '2026-12-04 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Ruling B lets every test inside `src/librarian/catalog/` die with the module. Mapping each catalog test to the LIVE functions it reached (grep of `crate::` uses inside catalog/, then each live function's other test callers) showed two groups that pinned live code only from inside catalog/: the nine prefix-uniqueness tests of `catalog/augmentation.rs` (they drove the live `text/entry_section.rs` `prefix_owners_among` + `refuse_taken_prefixes_among`, run by doc(create)/doc(update)/rekey_prefix, through the `#[cfg(test)]` wrapper `refuse_taken_prefixes`; `create.rs` tests say "whose own tests pin the policy" and pinned only the wiring), and four `catalog/dual_write.rs` tests of `text/twin_write.rs` `entry_text` (mark is max(mark,num); write_mark=false; no-frontmatter refusal).

**What I did:** ported both groups to the live modules before deleting (E8-5 T4 commit 2350f5ae9), then deleted catalog/ (e6b8d3df1).

**Worth keeping:** a "tests go with the module" ruling is safe only after checking, per test, whether its subject is defined in the module or merely called from it; a `#[cfg(test)]` wrapper in a doomed module is the tell. Without the scout the prefix-owner policy (archived owner, external_prefix, F/W exemption, uncitable prefixes, backslash spelling, per-repository scope) would have had no unit test left.

## Closed

Learned: the rule or the fact is written where the evidence points. Skill: name what each deleted test asserts; move those with a living subject.

Evidence: ~/work/claude/claude-plugins/codescout-companion/skills/reconnaissance/references/seam-classes.md:16
